//! Resolve story camera cues after inventory has supplied local grip positions.
use super::*;

#[derive(Deserialize)]
#[serde(untagged)]
pub(in crate::story::rig) enum Sequence {
    Mode(String),
    Manual(Vec<Cue>),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::story::rig) struct Cue {
    at: f64,
    view: String,
    target: Option<String>,
}

fn root(l: &Layer) -> Result<()> {
    ensure!(
        l.parent.is_none()
            && !l.fixed
            && l.count.unwrap_or(1) == 1
            && l.start.is_none()
            && l.end.is_none()
            && l.parallax.unwrap_or(1.) == 1.
            && l.rotation.unwrap_or_default() == 0.
            && l.keys
                .iter()
                .all(|k| k.rotation.is_none() && k.scale.is_none()),
        "camera needs an unrotated full-scene subject with constant scale"
    );
    scalar(2, l.scale.unwrap_or(1.))?;
    Ok(())
}

fn face(scene: &Scene, target: &str, tight: bool) -> Result<Shot> {
    let mut actors = scene.layers.iter().enumerate().filter(|(_, l)| {
        l.kind == "character"
            && (l.character.as_deref() == Some(target) || l.id.as_deref() == Some(target))
    });
    let (i, l) = actors
        .next()
        .with_context(|| format!("unknown camera actor {target}"))?;
    ensure!(actors.next().is_none(), "ambiguous camera actor {target}");
    root(l)?;
    Ok(Face(i, tight))
}

fn detail(scene: &Scene, l: &Layer) -> Result<Shot> {
    let mut point = l.center.context("detail needs a positioned object")?;
    let mut scale = l.scale.unwrap_or(1.);
    ensure!(
        !l.fixed
            && l.start.is_none()
            && l.end.is_none()
            && l.keys.is_empty()
            && l.parallax.unwrap_or(1.) == 1.
            && l.count.unwrap_or(1) == 1
            && matches!(l.kind.as_str(), "image" | "prop"),
        "detail needs a stationary image or prop"
    );
    if let Some(id) = &l.parent {
        let holder = scene
            .layers
            .iter()
            .find(|p| p.id.as_ref() == Some(id))
            .context("missing detail parent")?;
        root(holder)?;
        ensure!(
            holder.keys.iter().all(|k| k.center.is_none()),
            "detail requires a stationary holder"
        );
        let origin = holder.center.context("missing holder position")?;
        let k = holder.scale.unwrap_or(1.);
        point = std::array::from_fn(|i| origin[i] + point[i] * k);
        scale *= k;
    }
    let [w, h] = l.size.context("detail needs object size")?;
    Ok(Detail(point, scale * (w / 80.).max(h / 64.)))
}

fn manual(scene: &Scene, cue: &Cue) -> Result<Shot> {
    if cue.view == "group" {
        ensure!(
            cue.target.is_none() && !scene.performances.is_empty(),
            "Camera group requires an acting scene and no target"
        );
        return Ok(Group);
    }
    if cue.view == "wide" {
        ensure!(cue.target.is_none(), "wide has no target");
        return Ok(Wide);
    }
    let target = cue.target.as_deref().context("missing camera target")?;
    match cue.view.as_str() {
        "close" | "follow" => face(scene, target, cue.view == "close"),
        "detail" => {
            let object = format!("object_{target}");
            let item = scene
                .layers
                .iter()
                .find(|l| l.id.as_ref() == Some(&object))
                .or_else(|| {
                    scene
                        .layers
                        .iter()
                        .find(|l| l.id.as_deref() == Some(target))
                })
                .with_context(|| format!("unknown camera object {target}"))?;
            detail(scene, item)
        }
        _ => bail!("unknown camera view {}", cue.view),
    }
}

fn automatic(scene: &Scene, duration: u64) -> Result<Vec<(u64, Shot)>> {
    let mut events = Vec::new();
    for l in scene.layers.iter().filter(|l| l.crossfade_from.is_some()) {
        events.push((ms(l.crossfade_at.unwrap_or_default())?, detail(scene, l)?));
    }
    for cue in &scene.performances {
        let at = ms(cue.at.context("missing performance time")?)?;
        events.push((at, face(scene, &cue.actor, false)?));
        let reaction = if scene.acting_group.is_some() && cue.partner == "everyone" {
            Wide
        } else {
            face(scene, &cue.partner, true)?
        };
        events.push((at + cue.response, reaction));
    }
    for cue in &scene.reactions {
        events.push((ms(cue.at)?, face(scene, &cue.actor, true)?));
    }
    for movement in &scene.blocking {
        if movement.individual() && movement.kind != "departs" {
            let start = ms(movement.at)?;
            let end = start + ms(movement.duration)?;
            events.retain(|(t, _)| *t < start.saturating_sub(359) || *t >= end);
            events.push((start, Group));
        } else if matches!(movement.kind.as_str(), "exit" | "departs") {
            events.push((ms(movement.at)?, Wide));
        }
    }
    ensure!(
        !events.is_empty(),
        "Camera auto needs a performance, device change or reaction"
    );
    // Prefer reactions over inserts too short to read, and reset after a pause.
    events.sort_by_key(|(at, shot)| (*at, !matches!(shot, Face(..))));
    let mut shots = Vec::new();
    for (i, &(at, shot)) in events.iter().enumerate() {
        if at + 120 > duration || shots.last().is_some_and(|&(t, _)| at < t + 360) {
            continue;
        }
        if matches!(shot, Detail(..))
            && events[i + 1..]
                .iter()
                .take_while(|(t, _)| *t < at + 360)
                .any(|(t, s)| matches!(s, Face(..)) && *t + 120 <= duration)
        {
            continue;
        }
        if shots.is_empty() && at >= 360 {
            shots.push((0, Wide));
        }
        let start = if shots.is_empty() { 0 } else { at };
        shots.push((start, shot));
        let next = events[i + 1..]
            .iter()
            .find(|&&(t, _)| t >= start + 360 && t + 120 <= duration)
            .map_or(duration, |e| e.0);
        if next >= at + 1800 && !matches!(shot, Group | Wide) {
            shots.push((at + 1200, Wide));
        }
    }
    ensure!(
        !shots.is_empty() && shots.len() <= 32,
        "use 1–32 shots and leave time for camera cues"
    );
    Ok(shots)
}

pub(in crate::story) fn direct(scene: &mut Scene, size: [u32; 2]) -> Result<()> {
    let Some(sequence) = scene.camera.as_mut().and_then(|c| c.shots.take()) else {
        return Ok(());
    };
    let duration = ms(scene.duration)?;
    let shots = match sequence {
        Sequence::Mode(mode) => {
            ensure!(mode == "auto", "use auto or a camera shot list");
            automatic(scene, duration)?
        }
        Sequence::Manual(cues) => {
            ensure!((1..=32).contains(&cues.len()), "use 1–32 camera shots");
            let mut shots = vec![];
            for cue in cues {
                let at = ms(cue.at)?;
                if shots.is_empty() && at > 0 {
                    shots.push((0, Wide));
                }
                ensure!(
                    at + 120 <= duration && shots.last().is_none_or(|&(prev, _)| at >= prev + 120),
                    "order camera shots and allow 0.12s each"
                );
                shots.push((at, manual(scene, &cue)?));
            }
            ensure!(shots.len() <= 32, "maximum 32 shots including opening wide");
            shots
        }
    };
    bake(scene, size, duration, &shots)
}
