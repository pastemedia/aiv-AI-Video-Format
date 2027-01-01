//! Bake author-friendly acting cues into the existing local tracks.
use super::*;
use std::collections::BTreeMap;
type Point = [f64; 2];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Character {
    pub id: String,
    pub human: Option<rig::human::Style>,
    pub profile: Option<String>,
    #[serde(default)]
    parts: BTreeMap<String, String>,
}
impl Character {
    pub(super) fn performer(id: String, slot: usize) -> Self {
        Self {
            id,
            human: Some(rig::human::Style::performer(slot)),
            profile: None,
            parts: BTreeMap::new(),
        }
    }
    pub fn apply(&self, parts: &mut [Layer]) {
        for p in parts {
            let Some(slot) = p.asset.as_deref().and_then(|a| a.strip_prefix("AivBot_")) else {
                continue;
            };
            if let Some(alias) =
                p.id.as_ref()
                    .and_then(|id| self.parts.get(id))
                    .or_else(|| self.parts.get(slot))
            {
                p.asset = Some(alias.clone());
            }
        }
    }
}
#[derive(Clone, Deserialize)]
#[serde(untagged)]
pub(super) enum Target {
    Point(Point),
    Layer(String),
    #[serde(skip)]
    Eyes(String),
}
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Reach {
    left: Option<Target>,
    right: Option<Target>,
}

#[derive(Clone, Default)]
pub(super) struct Drive {
    pub clip: Option<(String, u64)>,
    pub mouth: Vec<Key>,
    pub speech: Vec<direction::Mouth>,
    pub turns: Vec<(u64, u64)>,
    pub grabs: [Vec<direction::Grab>; 2],
    pub gaze: Vec<Point>,
    pub arms: [Vec<Point>; 2],
    pub strides: usize,
    pub runs: Vec<u64>,
    pub walks: Vec<(u64, u64, usize)>,
}
fn path(l: &mut Layer, duration: u64, human: bool) -> Result<()> {
    let Some(points) = l.walk_path.take() else {
        return Ok(());
    };
    ensure!(
        (2..=64).contains(&points.len())
            && l.keys.is_empty()
            && l.center.is_none()
            && matches!(l.action.as_deref(), None | Some("walk")),
        "walkPath needs 2–64 points and replaces center, keys and action"
    );
    let mut lengths = Vec::new();
    let mut total = 0.;
    for pair in points.windows(2) {
        let [x, y] = pair[0];
        let d = (x - pair[1][0]).hypot(y - pair[1][1]);
        ensure!(
            d.is_finite() && d > 0.,
            "walkPath needs distinct consecutive points"
        );
        total += d;
        lengths.push(total);
    }
    l.center = Some(points[0]);
    l.action = Some("walk".into());
    let stride = if human { 96. } else { 145. };
    l.drive.strides = ((total / (stride * l.scale.unwrap_or(1.))).round() as usize)
        .clamp(1, 32.min((duration / 4) as usize));
    for (distance, p) in lengths.into_iter().zip(points.into_iter().skip(1)) {
        l.keys.push(Key {
            center: Some(p),
            at: duration as f64 / 1000. * distance / total,
            ease: Some("linear".into()),
            ..Default::default()
        });
    }
    Ok(())
}

fn parse_story_ease(ease: Option<&str>, path_linear: bool) -> (bool, Option<aiv_ir::Ease>) {
    if path_linear {
        return (false, None);
    }
    let Some(raw) = ease else {
        return (true, None);
    };
    let low = raw.trim().to_ascii_lowercase();
    match low.as_str() {
        "linear" => (false, None),
        "smooth" => (true, None),
        "hold" | "step" => (false, Some(aiv_ir::Ease::Hold)),
        "ease-in" => (true, Some(aiv_ir::Ease::EaseIn)),
        "ease-out" => (true, Some(aiv_ir::Ease::EaseOut)),
        "ease-in-out" => (true, Some(aiv_ir::Ease::EaseInOut)),
        "overshoot" => (true, Some(aiv_ir::Ease::Overshoot)),
        "bounce" => (true, Some(aiv_ir::Ease::Bounce)),
        _ => {
            if let Some(inner) = low
                .strip_prefix("bezier(")
                .and_then(|s| s.strip_suffix(')'))
            {
                let nums: Vec<f64> = inner
                    .split(',')
                    .filter_map(|p| p.trim().parse::<f64>().ok())
                    .collect();
                if nums.len() == 4 {
                    return (
                        true,
                        Some(aiv_ir::Ease::Bezier {
                            x1: nums[0],
                            y1: nums[1],
                            x2: nums[2],
                            y2: nums[3],
                        }),
                    );
                }
            }
            (true, None)
        }
    }
}

pub(super) fn sample(l: &Layer, t: f64, default: Point) -> Point {
    let mut a = l.center.unwrap_or(default);
    let mut previous = 0.;
    for k in &l.keys {
        let Some(b) = k.center else { continue };
        let at = (k.at * 1000.).round();
        if t < at {
            let raw_u = ((t - previous) / (at - previous)).clamp(0., 1.);
            let (smooth, ease) = parse_story_ease(k.ease.as_deref(), k.path_linear);
            let u = aiv_ir::eval_ease(raw_u, smooth, ease.as_ref());
            return [a[0] + u * (b[0] - a[0]), a[1] + u * (b[1] - a[1])];
        }
        a = b;
        previous = at;
    }
    a
}

// Both links point down at angle zero. Clamp to the reachable annulus.
pub(super) fn solve([x, y]: Point, sign: f64) -> Point {
    let (a, b) = (60., 76.);
    let d = x.hypot(y).clamp(16., 136.);
    let elbow = -sign
        * ((d * d - a * a - b * b) / (2. * a * b))
            .clamp(-1., 1.)
            .acos();
    let shoulder = (-x).atan2(y) - (b * elbow.sin()).atan2(a + b * elbow.cos());
    [shoulder.to_degrees(), elbow.to_degrees()]
}
fn tracking(l: &Layer, scene: &Scene, default: Point, start: u64, len: u64) -> Result<Drive> {
    let mut drive = l.drive.clone();
    if l.look_at.is_none() && l.reach.is_none() {
        return Ok(drive);
    }
    ensure!(
        l.parent.is_none()
            && l.rotation.unwrap_or_default() == 0.
            && l.keys
                .iter()
                .all(|k| k.rotation.is_none() && k.scale.is_none()),
        "tracking needs an unrotated scene root with constant scale"
    );
    let scale = l.scale.unwrap_or(1.);
    scalar(2, scale)?;
    let n = len.div_ceil(50).min(128);
    let follow = |target: &Target| -> Result<Vec<Point>> {
        let dest = match target {
            Target::Point(p) => {
                pair(*p)?;
                None
            }
            Target::Layer(id) | Target::Eyes(id) => {
                let other = scene
                    .layers
                    .iter()
                    .find(|v| v.id.as_ref() == Some(id))
                    .with_context(|| format!("unknown target {id}"))?;
                ensure!(
                    other.parent.is_none() && other.fixed == l.fixed && other.keys.len() <= 128,
                    "target must be a scene root in the same space"
                );
                Some((other, ms(other.start.unwrap_or(0.))?))
            }
        };
        let mut result = vec![];
        for i in 0..=n {
            let t = (len as f64 * i as f64 / n as f64).round();
            let p = sample(l, t, default);
            let q = match target {
                Target::Point(p) => *p,
                Target::Layer(_) | Target::Eyes(_) => {
                    let (other, offset) = dest.unwrap();
                    let mut point = sample(other, t + start as f64 - offset as f64, default);
                    if matches!(target, Target::Eyes(_)) {
                        point[1] -= 120. * other.scale.unwrap_or(1.);
                    }
                    point
                }
            };
            result.push([(q[0] - p[0]) / scale, (q[1] - p[1]) / scale]);
        }
        Ok(result)
    };
    if let Some(t) = &l.look_at {
        drive.gaze = follow(t)?;
    }
    if let Some(r) = &l.reach {
        ensure!(
            r.left.is_some() || r.right.is_some(),
            "reach needs left or right"
        );
        for (index, target) in [&r.left, &r.right].into_iter().enumerate() {
            let Some(target) = target else { continue };
            let sign = if index == 0 { -1. } else { 1. };
            let angles = &mut drive.arms[index];
            for [x, y] in follow(target)? {
                let mut a = solve([x - sign * 62., y + 26.], sign);
                if let Some(last) = angles.last() {
                    a[0] += 360. * ((last[0] - a[0]) / 360.).round();
                }
                angles.push(a);
            }
        }
    }
    Ok(drive)
}
fn voice(d: &mut Drive, alias: String, len: u64, bytes: &[u8]) -> Result<()> {
    let wave = aiv_audio::parse(bytes)?;
    let length = (wave.frames() / 48).min(len);
    ensure!(
        (16..=12000).contains(&length),
        "use a voice clip between 16 ms and 12 seconds per shot"
    );
    let n = length.div_ceil(80).min(127);
    let levels: Vec<_> = (0..n)
        .map(|i| wave.rms(i * length * 48 / n, (i + 1) * length * 48 / n))
        .collect();
    let peak = levels.iter().copied().fold(0.01_f64, f64::max);
    for (i, v) in levels.into_iter().enumerate() {
        let amount = if v < peak * 0.055 {
            0.
        } else {
            (v / peak).sqrt()
        };
        d.mouth.push(Key {
            at: (i as f64 + 0.5) * length as f64 / n as f64 / 1000.,
            scale: Some(0.22 + 0.85 * amount),
            ..Default::default()
        });
    }
    d.mouth.push(Key {
        at: length as f64 / 1000.,
        scale: Some(0.22),
        ..Default::default()
    });
    d.clip = Some((alias, length));
    Ok(())
}
pub(super) fn prepare(
    story: &mut Story,
    size: [u32; 2],
    voices: &mut Assets,
    load: &mut impl FnMut(&str) -> Result<Vec<u8>>,
) -> Result<()> {
    let mut names = BTreeSet::new();
    ensure!(
        story.characters.len() <= 128,
        "maximum 128 character definitions"
    );
    for c in &story.characters {
        ensure!(
            names.insert(name(Some(&c.id), "", 0)?) && c.human.is_some() == c.parts.is_empty(),
            "use a unique character id with either human or parts"
        );
        if let Some(style) = &c.human {
            style.validate()?;
        }
        for (slot, alias) in &c.parts {
            ensure!(
                matches!(
                    slot.as_str(),
                    "head"
                        | "body"
                        | "link"
                        | "hand"
                        | "shoe"
                        | "leftArm"
                        | "rightArm"
                        | "leftForearm"
                        | "rightForearm"
                        | "leftHand"
                        | "rightHand"
                        | "leftLeg"
                        | "rightLeg"
                        | "leftFoot"
                        | "rightFoot"
                ),
                "unknown character part {slot}"
            );
            name(Some(alias), "", 0)?;
        }
    }
    let generated = sound::install(story, voices)?;
    let mut bytes = voices.values().map(Vec::len).sum::<usize>();
    let mut resolve_voice = |alias: &str, voices: &mut Assets| -> Result<()> {
        name(Some(alias), "", 0)?;
        ensure!(!generated.contains(alias), "reserved effect alias {alias}");
        ensure!(
            !story.art.iter().any(|a| a.id == alias) && rig::asset(alias).is_none(),
            "voice alias conflicts with artwork"
        );
        if !voices.contains_key(alias) {
            let data = load(alias).with_context(|| format!("missing voice {alias}"))?;
            bytes += data.len();
            ensure!(bytes <= 64 * 1024 * 1024, "voice budget exceeded");
            voices.insert(alias.to_owned(), data);
        }
        Ok(())
    };
    let total_ms: u64 = story
        .scenes
        .iter()
        .map(|s| ms(s.duration))
        .collect::<Result<Vec<_>>>()?
        .into_iter()
        .sum();
    story.movie_tracks = sound::prepare_movie(
        &story.audio,
        total_ms,
        &story.audio_presets,
        story.bpm.unwrap_or(120.),
        voices,
        &mut resolve_voice,
    )
    .context("audio")?;
    let mut actors = 0;
    let mut work = 0;
    for si in 0..story.scenes.len() {
        let (previous, current) = story.scenes.split_at_mut(si);
        let scene = &mut current[0];
        world::carry(scene, previous.last()).with_context(|| format!("scenes[{si}].carry"))?;
        ensure!(
            scene.reactions.len() <= 64,
            "maximum 64 reactions per scene"
        );
        let mut seen = std::collections::BTreeSet::new();
        for cue in &scene.reactions {
            let at = ms(cue.at)?;
            ensure!(
                at < ms(scene.duration)? && seen.insert((&cue.actor, at)),
                "duplicate or out-of-shot reaction for {}",
                cue.actor
            );
            ensure!(
                scene.carry.contains(&cue.actor) && rig::FACES.contains(&cue.name.as_str()),
                "reaction requires a carried character and known expression"
            );
            let l = scene
                .layers
                .iter_mut()
                .find(|l| l.id.as_ref() == Some(&cue.actor) && l.kind == "character")
                .context("reaction target must be a character")?;
            if at == 0 {
                l.expression = Some(cue.name.clone());
            } else {
                l.expressions.push(rig::Expression {
                    at: cue.at,
                    name: cue.name.clone(),
                });
            }
        }
        performance::prepare(scene, size).with_context(|| format!("scenes[{si}].performances"))?;
        physics::simulate(scene, size, &mut work)
            .with_context(|| format!("scenes[{si}].physics"))?;
        let titles = sound::prepare(
            scene,
            &story.audio_presets,
            story.bpm.unwrap_or(120.),
            voices,
            &mut resolve_voice,
        )
        .with_context(|| format!("scenes[{si}].audio"))?;
        for l in &mut scene.layers {
            if l.moves.is_none()
                && l.walk_path.is_none()
                && l.reach.is_none()
                && l.look_at.is_none()
                && l.voice.is_none()
            {
                continue;
            }
            actors += 1;
            ensure!(
                actors <= 256
                    && l.kind == "character"
                    && l.count.unwrap_or(1) == 1
                    && l.keys.len() <= 128,
                "use up to 256 individual scene characters for motion cues"
            );
            let len =
                ms(l.end.unwrap_or(scene.duration))?.saturating_sub(ms(l.start.unwrap_or(0.))?);
            ensure!(len >= 16, "character needs at least 16 ms");
            let human = story
                .characters
                .iter()
                .any(|c| Some(&c.id) == l.character.as_ref() && c.human.is_some());
            if l.moves.is_some() {
                ensure!(human, "moves require a named human character");
                locomotion::prepare(l, len).with_context(|| format!("scenes[{si}].moves"))?;
            }
            path(l, len, human)?;
        }
        direction::prepare(scene, size, titles, |alias| {
            resolve_voice(alias, voices)?;
            direction::envelope(&voices[alias])
        })
        .with_context(|| format!("scenes[{si}]"))?;
        for i in 0..scene.layers.len() {
            let l = &scene.layers[i];
            if l.look_at.is_none() && l.reach.is_none() && l.voice.is_none() {
                continue;
            }
            let start = ms(l.start.unwrap_or(0.))?;
            let len = ms(l.end.unwrap_or(scene.duration))? - start;
            let mut drive = tracking(l, scene, size.map(|v| v as f64 / 2.), start, len)
                .with_context(|| format!("scenes[{si}].layers[{i}]"))?;
            if let Some(alias) = &l.voice {
                resolve_voice(alias, voices)?;
                voice(&mut drive, alias.clone(), len, &voices[alias])
                    .with_context(|| format!("voice {alias}"))?;
            }
            let l = &mut scene.layers[i];
            l.drive = drive;
            l.voice = None;
            l.look_at = None;
            l.reach = None;
        }
    }
    Ok(())
}
