//! Bake visual cues into ordinary SVG assets and non-overlapping image spans.
use super::*;
mod tween;
use svgtypes::{SimplePathSegment as Segment, SimplifyingPathParser};
pub(super) use tween::Tween;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Look {
    id: String,
    grade: Option<aiv_ir::Grade>,
    background: Option<String>,
    atmosphere: Option<Air>,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Air {
    Mist,
    Aurora,
    Dust,
    Clear,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Material {
    Wood,
    Linen,
    Metal,
    Water,
}

pub(super) fn prepare(story: &mut Story, size: [u32; 2]) -> Result<()> {
    tween::prepare(&mut story.tweens)?;
    let mut ids = BTreeSet::new();
    ensure!(story.looks.len() <= 32, "maximum 32 looks");
    for look in &story.looks {
        ensure!(
            ids.insert(name(Some(&look.id), "", 0)?),
            "duplicate look {}",
            look.id
        );
        if let Some(c) = &look.background {
            color(c)?;
        }
    }
    let [w, h] = size.map(f64::from);
    for scene in &mut story.scenes {
        if let Some(id) = &scene.look {
            let look = story
                .looks
                .iter()
                .find(|l| &l.id == id)
                .with_context(|| format!("unknown look {id}"))?;
            scene.grade = scene.grade.take().or_else(|| look.grade.clone());
            scene.background = scene.background.take().or_else(|| look.background.clone());
            scene.atmosphere = scene.atmosphere.or(look.atmosphere);
        }
        let Some(air) = scene.atmosphere else {
            continue;
        };
        let (colors, y, alpha, extent) = match air {
            Air::Clear => continue,
            Air::Mist => (["#CEE6F1", "#E9F4FF", "#C4D4EE"], 0.65, 0.28, [1.15, 0.36]),
            Air::Dust => (["#FFB96F", "#F79B5D", "#FFDC9E"], 0.48, 0.22, [0.97, 0.82]),
            Air::Aurora => (["#30FFCF", "#68B7FF", "#B95CFF"], 0.23, 0.22, [0.84, 0.52]),
        };
        for (i, c) in colors.iter().enumerate() {
            let x = 0.1 + 0.37 * i as f64;
            let d = if i == 1 { -1. } else { 1. };
            scene.layers.push(Layer {
                id: Some(format!("airGlow{i}")),
                kind: "light".into(),
                fixed: true,
                depth: 90,
                size: Some([w * extent[0], h * extent[1]]),
                center: Some([x * w, (y + d * 0.07) * h]),
                color: Some(c.to_string()),
                opacity: Some(alpha),
                keys: vec![Key {
                    at: scene.duration,
                    center: Some([(x + d * 0.18) * w, (y - d * 0.06) * h]),
                    ..Default::default()
                }],
                ..Default::default()
            });
        }
    }
    Ok(())
}

type Point = [f64; 2];
struct Command(char, Vec<Point>);
fn path(d: &str) -> Result<Vec<Command>> {
    ensure!(
        d.len() <= 4096 && !d.contains(['a', 'A']),
        "use up to 4096 path bytes and Bézier curves instead of arcs"
    );
    let mut out = Vec::new();
    for item in SimplifyingPathParser::from(d) {
        let cmd = match item.context("invalid SVG path")? {
            Segment::MoveTo { x, y } => Command('M', vec![[x, y]]),
            Segment::LineTo { x, y } => Command('L', vec![[x, y]]),
            Segment::Quadratic { x1, y1, x, y } => Command('Q', vec![[x1, y1], [x, y]]),
            Segment::CurveTo {
                x1,
                y1,
                x2,
                y2,
                x,
                y,
            } => Command('C', vec![[x1, y1], [x2, y2], [x, y]]),
            Segment::ClosePath => Command('Z', vec![]),
        };
        ensure!(
            cmd.1.iter().flatten().all(|v| v.abs() <= 1000.),
            "path coordinate outside -1000..1000"
        );
        ensure!(out.len() < 96, "maximum 96 path commands");
        out.push(cmd);
    }
    ensure!(
        out.first().is_some_and(|c| c.0 == 'M')
            && out.iter().any(|c| matches!(c.0, 'L' | 'Q' | 'C')),
        "path needs a move and a drawable segment"
    );
    Ok(out)
}
fn mix(a: Point, b: Point, t: f64) -> Point {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

// De Casteljau subdivision keeps the partial stroke on the original curve.
fn trace(from: &[Command], to: &[Command], t: f64, draw: bool) -> String {
    let mut left = if draw {
        t * from.iter().filter(|c| c.0 != 'M').count() as f64
    } else {
        f64::INFINITY
    };
    let mut out = String::new();
    let mut last = [0.; 2];
    let mut start = last;
    for (a, b) in from.iter().zip(to) {
        let mut pts: Vec<_> = a.1.iter().zip(&b.1).map(|(&p, &q)| mix(p, q, t)).collect();
        let mut code = a.0;
        if code == 'M' {
            start = pts[0]
        } else {
            if left <= 0. {
                break;
            }
            if code == 'Z' && left >= 1. {
                last = start;
            }
            if left < 1. {
                if code == 'Z' {
                    code = 'L';
                    pts.push(start)
                }
                for i in 0..pts.len() {
                    for j in (i..pts.len()).rev() {
                        pts[j] = mix(if j == 0 { last } else { pts[j - 1] }, pts[j], left);
                    }
                }
            }
            left -= 1.;
        }
        out.push(code);
        for p in pts {
            write!(out, "{:.3} {:.3} ", p[0], p[1]).unwrap();
            last = p;
        }
    }
    out
}

fn texture(m: Material, fill: &str) -> String {
    let mut body = format!("<rect width='100' height='100' fill='{fill}'/>");
    for i in 0..64 {
        let y = i as f64 * 1.5625;
        let tint = if i % 2 == 0 { "#FFFFFF" } else { "#111329" };
        let f = (i * 47 % 31) as f64 / 31.;
        let (d, width, alpha) = match m {
            Material::Linen => (format!("M0 {y}H100M{y} 0V100"), 0.54, 0.21),
            Material::Metal => (
                format!("M0 {y}H100"),
                1.62,
                0.45 * (0.5 + 0.5 * (y * 0.18).sin()) + f * 0.1,
            ),
            Material::Wood => (
                format!("M0 {y}q22 {} 48 0t52 0", f * 9. - 4.),
                0.25 + f,
                0.19,
            ),
            Material::Water => (
                format!("M{} {y}q7 -1.2 14 0t10 0", f * 91. - 6.),
                0.25 + f * 0.65,
                0.12 + f * 0.32,
            ),
        };
        write!(body,"<path d='{d}' fill='none' stroke='{tint}' stroke-width='{width:.3}' opacity='{alpha:.3}'/>").unwrap();
    }
    body
}

fn save(art: &mut rig::human::Artwork, body: String, reflection: Option<f64>) -> Result<String> {
    let mut svg = format!(
        "<svg xmlns='http://www.w3.org/2000/svg' preserveAspectRatio='none' viewBox='0 0 100 {}'>{body}",
        if reflection.is_some() { 200 } else { 100 }
    );
    if let Some(a) = reflection {
        ensure!((0.0..=1.).contains(&a), "reflection must be 0–1");
        write!(
            svg,
            "<g transform='translate(0 200) scale(1 -1)' opacity='{a}'>{body}</g>"
        )?;
    }
    svg.push_str("</svg>");
    let alias = format!("Visual_{}", &aiv_container::hash(svg.as_bytes())[..32]);
    art.entry(alias.clone()).or_insert(svg);
    ensure!(art.len() <= 1024, "generated artwork limit exceeded");
    Ok(alias)
}

pub(super) fn expand(
    tweens: &[Tween],
    l: &mut Layer,
    len: u64,
    fps: u32,
    art: &mut rig::human::Artwork,
) -> Result<Vec<Layer>> {
    ensure!(
        l.asset.is_none() && l.gradient.is_none(),
        "vector and texture generate their own artwork"
    );
    let fill = l.color.take().unwrap_or_else(|| "#FFFFFF".into());
    color(&fill)?;
    let [w, h] = l.size.context("vector and texture require size")?;
    positive(w)?;
    positive(h)?;
    if let Some(m) = l.material.take() {
        l.kind = "image".into();
        l.asset = Some(save(art, texture(m, &fill), None)?);
        return Ok(vec![]);
    }
    ensure!(l.kind == "vector", "texture needs material");
    let tween = l
        .tween
        .as_ref()
        .map(|id| {
            tweens
                .iter()
                .find(|s| &s.id == id)
                .with_context(|| format!("unknown tween {id}"))
        })
        .transpose()?;
    ensure!(
        tween.is_none() || (l.d.is_none() && l.morph.is_none() && l.draw.is_none()),
        "tween replaces d, morph and draw"
    );
    let from = if tween.is_some() {
        vec![]
    } else {
        path(l.d.as_deref().context("vector needs d or tween")?)?
    };
    let target = l.morph.as_deref().map(path).transpose()?;
    let to = target.as_ref().unwrap_or(&from);
    ensure!(
        from.len() == to.len() && from.iter().zip(to).all(|(a, b)| a.0 == b.0),
        "morph must use matching path commands"
    );
    ensure!(
        l.draw.is_none() || (target.is_none() && l.stroke.is_none()),
        "draw replaces stroke and morph"
    );
    let paint = if let Some(width) = l.draw.or(l.stroke) {
        ensure!(
            (0.01..=100.).contains(&width),
            "stroke width must be 0.01–100"
        );
        format!(
            "fill='none' stroke='{fill}' stroke-width='{width}' stroke-linecap='round' stroke-linejoin='round'"
        )
    } else {
        format!("fill='{fill}'")
    };
    let animated = tween.is_some() || target.is_some() || l.draw.is_some();
    let n = if animated {
        (len * fps as u64).div_ceil(1000).clamp(2, 96).min(len)
    } else {
        1
    };
    ensure!(!animated || n >= 2, "animation needs at least 2 ms");
    let n = if let Some(seq) = tween {
        seq.samples(n, len)?
    } else {
        n
    };
    let mut parts = vec![];
    // An empty stroke has no drawable SVG. Leave the first frame blank.
    for i in u64::from(l.draw.is_some())..n {
        let t = if n == 1 {
            1.
        } else {
            i as f64 / (n - 1) as f64
        };
        let d = if let Some(seq) = tween {
            seq.frame(i, n)
        } else {
            trace(&from, to, t, l.draw.is_some())
        };
        let asset = save(art, format!("<path d='{d}' {paint}/>"), l.reflection)?;
        if n == 1 && l.reflection.is_none() {
            l.kind = "image".into();
            l.asset = Some(asset);
            return Ok(parts);
        }
        let reflected = l.reflection.is_some();
        parts.push(Layer {
            id: Some(format!("frame{i}")),
            kind: "image".into(),
            asset: Some(asset),
            size: Some([w, if reflected { 2. * h } else { h }]),
            center: Some([0., if reflected { h / 2. } else { 0. }]),
            start: Some((len * i / n) as f64 / 1000.),
            end: Some((len * (i + 1) / n) as f64 / 1000.),
            clip: l.clip,
            mask: l.mask.clone(),
            blend: l.blend.clone(),
            shadow: l.shadow.clone(),
            ..Default::default()
        });
    }
    l.kind = "group".into();
    l.size = None;
    l.mask = None;
    l.clip = None;
    l.blend = None;
    l.shadow = None;
    Ok(parts)
}
