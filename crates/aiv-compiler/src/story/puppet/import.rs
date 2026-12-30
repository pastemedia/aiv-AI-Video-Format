use super::*;
use std::collections::BTreeMap;

fn split(d: &mut Definition, svg: &str) -> Result<()> {
    let ([w, h], groups) = aiv_assets::puppet::split_svg(svg)?;
    let mut anchors = BTreeMap::new();
    for group in &groups {
        let [x, y, width, height] = group.bounds;
        let binding = d.joints.get(&group.id);
        let motion = binding
            .and_then(|b| b.motion)
            .unwrap_or_else(|| infer(&group.id));
        let [u, v] = match motion {
            Motion::Wag | Motion::Nod => [0.5, 0.85],
            Motion::Step | Motion::Opposite => [0.5, 0.1],
            Motion::Flap if group.id == "rightWing" => [0.1, 0.5],
            Motion::Flap => [0.9, 0.5],
            _ => [0.5, 0.5],
        };
        let point = binding
            .and_then(|b| b.at)
            .unwrap_or([x + u * width, y + v * height]);
        pair(point)?;
        ensure!(
            anchors.insert(group.id.clone(), point).is_none(),
            "duplicate group {}",
            group.id
        );
    }
    // Keep every part on the original canvas. Subtract the parent anchor
    // for local translation and the viewport midpoint for the image pivot.
    for g in groups {
        let binding = d.joints.remove(&g.id).unwrap_or_default();
        let parent = binding
            .parent
            .or_else(|| (g.id != "body" && anchors.contains_key("body")).then(|| "body".into()));
        let [px, py] = match &parent {
            Some(id) => *anchors
                .get(id)
                .with_context(|| format!("missing parent {id}"))?,
            None => [w / 2., h / 2.],
        };
        let [x, y] = anchors[&g.id];
        d.parts.push(Part {
            id: g.id.clone(),
            asset: g.id,
            parent,
            center: Some([x - px, y - py]),
            pivot: Some([x - w / 2., y - h / 2.]),
            size: Some([w, h]),
            drawing: Some(g.svg),
            bounds: Some(g.bounds),
            motion: binding.motion,
            clip: binding.clip,
        });
    }
    ensure!(d.joints.is_empty(), "unknown joint in {}", d.id);
    Ok(())
}

pub(in crate::story) fn prepare(
    story: &mut Story,
    load: &mut impl FnMut(&str) -> Result<Vec<u8>>,
) -> Result<()> {
    ensure!(
        story.motions.len() <= 64 && story.rigs.len() <= 64,
        "maximum 64 motions and 64 rigs"
    );
    let mut ids = BTreeSet::new();
    for c in &story.motions {
        ensure!(
            ids.insert(name(Some(&c.id), "", 0)?)
                && (2..=9).contains(&c.angles.len())
                && c.angles.iter().all(|a| a.abs() <= 360.)
                && c.angles.first() == c.angles.last(),
            "motion {} needs a unique id and 2–9 angles within ±360 ending at the first angle",
            c.id
        );
    }
    let mut budget = 16 * 1024 * 1024;
    for d in &mut story.rigs {
        ensure!(d.svg.is_some() || d.joints.is_empty(), "joints require svg");
        ensure!(d.image.is_some() || d.bend.is_none(), "bend requires image");
        if d.svg.is_some() || d.image.is_some() {
            ensure!(
                d.base.is_none() && d.parts.is_empty() && !(d.svg.is_some() && d.image.is_some()),
                "choose parts, svg or image"
            );
        }
        if let Some(mut svg) = d.svg.take() {
            if svg.contains("{{") {
                story
                    .illustration
                    .context("select an illustration palette")?
                    .resolve(&mut svg);
                ensure!(!svg.contains("{{"), "unknown illustration color");
            }
            split(d, &svg).with_context(|| format!("rig {}", d.id))?;
        } else if let Some(alias) = &d.image {
            name(Some(alias), "", 0)?;
            let data = if let Some(art) = story.art.iter().find(|a| &a.id == alias) {
                match (&art.svg, &art.png) {
                    (Some(svg), None) => svg.as_bytes().to_vec(),
                    (None, Some(png)) => STANDARD.decode(png)?,
                    _ => bail!("expected one SVG or PNG"),
                }
            } else {
                aiv_assets::still_image(load(alias)?)?
            };
            let (size, frames) =
                aiv_assets::puppet::bend_frames(&data, d.bend.unwrap_or(0.16), &mut budget)?;
            d.dimensions = size.map(f64::from);
            for bytes in frames {
                let key = format!("Bend_{}", &aiv_container::hash(&bytes)[..32]);
                story.generated.entry(key.clone()).or_insert(bytes);
                d.frames.push(key);
            }
        }
    }
    validate(&story.rigs, &story.motions)
}

#[cfg(test)]
mod tests {
    use crate::story::{compile, expand};
    const FISH: &str = include_str!("../../../../../examples/quick-puppet.json");
    const LAGOON: &str = include_str!("../../../../../examples/lagoon.json");

    #[test]
    fn groups_keep_registration_and_reuse_frames() {
        let project = compile(LAGOON, |_| panic!("self-contained")).unwrap();
        assert_eq!(
            project
                .assets
                .keys()
                .filter(|id| id.starts_with("Bend_"))
                .count(),
            8
        );
        assert_eq!(
            project
                .assets
                .keys()
                .filter(|id| id.starts_with("Rig_"))
                .count(),
            3
        );
        assert_eq!(project.source.matches("Rotate pearl__fin ").count(), 28);
        assert!(
            project
                .source
                .contains("Parent: pearl__body\n    Pivot: -101,6")
        );
        assert!(
            project
                .source
                .contains("Rotate pearl__tail from 16 to 0 from 5785ms to 6000ms")
        );
        assert_eq!(expand(LAGOON).unwrap(), project.source);
        let inferred = expand(FISH).unwrap();
        assert!(inferred.contains("Rotate layer1__tail"));
        assert!(inferred.contains("Parent: layer1__body\n    Pivot: -32,0"));
    }

    #[test]
    fn malformed_groups_and_loops_fail() {
        for (a, b) in [
            ("id='body'", "id='tail'"),
            ("id='tail'", ""),
            ("0 0 160", "2 0 160"),
            ("<g id='tail'>", "<script/><g id='tail'>"),
            ("<g id='tail'>", "<circle r='4'/><g id='tail'>"),
            (r#""at":[48,45]"#, r#""parent":"tail""#),
            (r#""at":[48,45]"#, r#""parent":"missing""#),
            (r#""tail":{"at""#, r#""typo":{"at""#),
        ] {
            assert!(expand(&FISH.replace(a, b)).is_err(), "{b}");
        }
        for (a, b) in [
            ("0,-16,0,16,0", "0,16"),
            ("0,-16,0,16,0", "0,361,0"),
            (r#""clip":"swim""#, r#""clip":"bad""#),
            (r#""clip":"swim""#, r#""clip":"swim","motion":"wag""#),
            (r#""bend":0.21"#, r#""bend":0.4"#),
        ] {
            assert!(expand(&LAGOON.replace(a, b)).is_err(), "{b}");
        }
    }

    #[test]
    fn png_input_uses_local_time_and_rejects_short_spans() {
        let story = r#"{"title":"Test","rigs":[{"id":"leaf","image":"leafArt"}],"scenes":[{"duration":2,"layers":[{"kind":"rig","rig":"leaf","cycles":1,"start":1}]}]}"#;
        let png = include_bytes!("../../../../../examples/output/lagoon.png");
        let load = |id: &str| {
            assert_eq!(id, "leafArt");
            Ok(png.to_vec())
        };
        let p = compile(story, load).unwrap();
        assert_eq!(p.assets.len(), 8);
        assert!(p.source.contains("Object layer1__frame8 image"));
        assert!(compile(&story.replace("\"start\":1", "\"start\":1.999"), load).is_err());
    }
}
