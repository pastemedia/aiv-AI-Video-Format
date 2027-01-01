//! Coordinated human performances on one scene clock.
use super::*;
use acting::Gesture;
use direction::{Beat, Head, Pose};

pub(super) const RESPONSE: u64 = 650;
pub(super) const VERBS: [&str; 6] = [
    "asks",
    "answers",
    "reassures",
    "thanks",
    "surprises",
    "congratulates",
];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Cue {
    pub actor: String,
    pub partner: String,
    pub at: Option<f64>,
    action: String,
    text: Option<String>,
    voice: Option<String>,
    #[serde(skip)]
    pub response: u64,
    #[serde(skip)]
    length: u64,
}

// Resolve timing before scenery and camera tracks are sampled. Voiced lines
// share the same cached recording lengths as Cast sequences.
pub(super) fn time(
    scene: &mut Scene,
    mut length: impl FnMut(&String) -> Result<u64>,
) -> Result<()> {
    let spoken = scene.performances.iter().any(|c| c.text.is_some());
    ensure!(
        !scene.fit_dialogue || spoken,
        "fitDialogue requires paired dialogue"
    );
    ensure!(
        !spoken || (scene.dialogue.is_empty() && scene.sequence.is_none()),
        "paired dialogue replaces other dialogue"
    );
    let mut next = blocking::opening(scene)?;
    for cue in &mut scene.performances {
        let at = match cue.at {
            Some(t) => ms(t)?,
            None if cue.text.is_some() => next,
            None => bail!("silent performances require at"),
        };
        ensure!(
            at >= next,
            "start each turn after the previous speech and reaction"
        );
        cue.at = Some(at as f64 / 1000.);
        cue.length = if let Some(text) = &cue.text {
            ensure!(
                !text.trim().is_empty() && text.chars().count() <= 150,
                "use 1–150 characters per line"
            );
            if let Some(alias) = &cue.voice {
                length(alias)?
            } else {
                (text.chars().count() as u64 * 78).clamp(800, 12000)
            }
        } else {
            ensure!(cue.voice.is_none(), "performance voice requires text");
            0
        };
        cue.response = RESPONSE.max(cue.length.saturating_sub(320));
        next = at + cue.response + 750;
    }
    if scene.fit_dialogue {
        scene.duration = ms(scene.duration)?.max(next + 200) as f64 / 1000.;
    }
    if spoken {
        ensure!(
            next <= ms(scene.duration)?,
            "extend the scene to fit speech and reactions"
        );
    }
    Ok(())
}

#[derive(Clone, Copy)]
struct Role(&'static str, Pose, Gesture, &'static str);

fn roles(action: &str) -> Result<[Role; 2]> {
    use Gesture::*;
    use Pose::*;
    Ok(match action {
        "asks" => [
            Role("curious", Shrug, Open, "curious"),
            Role("surprised", Present, Open, "neutral"),
        ],
        "answers" => [
            Role("neutral", Present, Point, "happy"),
            Role("curious", Bow, Relaxed, "happy"),
        ],
        "reassures" => [
            Role("happy", Present, Open, "happy"),
            Role("sad", Bow, Relaxed, "happy"),
        ],
        "thanks" => [
            Role("happy", Bow, Open, "happy"),
            Role("happy", Present, Thumbs, "wink"),
        ],
        "surprises" => [
            Role("wink", Stretch, Peace, "happy"),
            Role("surprised", Shrug, Open, "laugh"),
        ],
        "congratulates" => [
            Role("laugh", Cheer, Thumbs, "happy"),
            Role("surprised", Cheer, Open, "happy"),
        ],
        _ => bail!("unknown performance {action}"),
    })
}

fn animate(l: &mut Layer, start: u64, role: Role) {
    let Role(mood, pose, gesture, end) = role;
    let seconds = |t: u64| t as f64 / 1000.;
    // Hold the rest pose through any pause before the next gesture.
    for (offset, p) in [
        (0, Pose::Stand),
        (230, pose),
        (390, pose),
        (680, Pose::Stand),
    ] {
        let t = start + offset;
        if t == 0 {
            l.pose = Some(p);
        } else {
            l.beats.push(Beat {
                at: seconds(t),
                pose: Some(p),
                head: None,
            });
        }
    }
    for (t, face) in [(start, mood), (start + 440, end)] {
        if t == 0 {
            l.expression = Some(face.into());
        } else {
            l.expressions.push(rig::Expression {
                at: seconds(t),
                name: face.into(),
            });
        }
    }
    l.hand_cues.push((start + 110, gesture));
    l.hand_cues.push((start + 590, Gesture::Relaxed));
}

pub(super) fn prepare(scene: &mut Scene, size: [u32; 2]) -> Result<()> {
    let Some(first) = scene.performances.first() else {
        ensure!(
            scene.acting_group.is_none(),
            "actingGroup needs performances"
        );
        return Ok(());
    };
    ensure!(
        scene.performances.len() <= 16,
        "maximum 16 performance cues per scene"
    );
    let duration = ms(scene.duration)?;
    let find = |name: &str| -> Result<usize> {
        let mut actors = scene
            .layers
            .iter()
            .enumerate()
            .filter(|(_, l)| l.kind == "character" && l.character.as_deref() == Some(name));
        let (i, l) = actors
            .next()
            .with_context(|| format!("missing performer {name}"))?;
        ensure!(
            actors.next().is_none()
                && l.id.is_some()
                && l.center.is_some()
                && l.start.is_none()
                && l.end.is_none()
                && l.parent.is_none()
                && l.action.is_none()
                && l.beats.is_empty()
                && l.pose.is_none()
                && l.expressions.is_empty()
                && l.hand_cues.is_empty()
                && l.look_at.is_none()
                && l.reach.is_none()
                && l.walk_path.is_none()
                && l.moves.is_none()
                && l.keys.is_empty()
                && l.count.unwrap_or(1) == 1,
            "{name} needs one stationary full-scene character with free acting tracks"
        );
        Ok(i)
    };
    let group = scene.acting_group.is_some();
    let names = scene
        .acting_group
        .clone()
        .unwrap_or_else(|| vec![first.actor.clone(), first.partner.clone()]);
    if group {
        ensure!(
            (3..=4).contains(&names.len()) && scene.performances.len() <= 10,
            "use 3–4 group members and up to 10 turns"
        );
    }
    let mut cast = std::collections::BTreeMap::new();
    let mut order = Vec::new();
    for name in &names {
        let index = find(name)?;
        ensure!(
            (!group || !name.eq_ignore_ascii_case("everyone"))
                && cast.insert(name, index).is_none(),
            "duplicate or reserved performer {name}"
        );
        ensure!(
            order
                .iter()
                .all(|&i: &usize| scene.layers[i].center.unwrap()[0]
                    != scene.layers[index].center.unwrap()[0]),
            "separate performers horizontally"
        );
        order.push(index);
    }
    if !group {
        order.sort_by(|&a, &b| {
            scene.layers[a].center.unwrap()[0].total_cmp(&scene.layers[b].center.unwrap()[0])
        });
    }
    blocking::stage(scene, &order, size)?;
    let mut focus = vec![Vec::new(); order.len()];
    let mut next = 0;
    for cue in &scene.performances {
        let at = ms(cue.at.context("missing performance time")?)?;
        ensure!(
            at >= next && at + 1400 <= duration,
            "allow 1.4s for each performance in time order"
        );
        let i = *cast.get(&cue.actor).context("unknown speaker")?;
        let everyone = group && cue.partner == "everyone";
        let j = if everyone {
            // Address the far side of the group at cue time without turning away from it.
            let pos = |k: usize| {
                motion::sample(&scene.layers[k], at as f64, scene.layers[k].center.unwrap())[0]
            };
            let speaker_x = pos(i);
            *order
                .iter()
                .max_by(|&&a, &&b| {
                    (pos(a) - speaker_x)
                        .abs()
                        .total_cmp(&(pos(b) - speaker_x).abs())
                })
                .unwrap()
        } else {
            *cast.get(&cue.partner).context("unknown listener")?
        };
        ensure!(i != j, "speaker and listener must differ");
        let [lead, response] = roles(&cue.action)?;
        let actor = &mut scene.layers[i];
        if let Some(text) = &cue.text {
            scene.dialogue.push(direction::Line {
                speaker: actor.id.clone().unwrap(),
                text: text.clone(),
                voice: cue.voice.clone(),
                at: cue.at,
                phonemes: None,
                duration: cue.voice.is_none().then_some(cue.length as f64 / 1000.),
            });
            actor.drive.turns.push((at, at + cue.length));
        }
        animate(actor, at, lead);
        let mut stagger = 0;
        for (slot, &k) in order.iter().enumerate() {
            focus[slot].push((at, if k == i { j } else { i }));
            if k == i {
                continue;
            }
            let listener = &mut scene.layers[k];
            if everyone || k == j {
                animate(listener, at + cue.response + stagger, response);
                stagger += 30;
            } else {
                listener.expressions.push(rig::Expression {
                    at: (at + cue.response + 100) as f64 / 1000.,
                    name: response.3.into(),
                });
            }
        }
        next = at + cue.response + 750;
    }
    for (&i, targets) in order.iter().zip(focus) {
        if group
            || scene
                .blocking
                .iter()
                .any(|m| m.kind == "crosses" || m.routed())
        {
            direct_attention(scene, i, &targets, duration)?;
        } else {
            let target = &scene.layers[targets[0].1];
            let id = target.id.clone().unwrap();
            let x = target.center.unwrap()[0];
            let actor = &mut scene.layers[i];
            actor.look_at = Some(motion::Target::Eyes(id));
            actor.head = Some(if x > actor.center.unwrap()[0] {
                Head::Right
            } else {
                Head::Left
            });
        }
    }
    Ok(())
}

// Each turn can contribute four pose beats and two head beats. Merge a
// simultaneous head and pose key so their clocks remain strictly increasing.
fn direct_attention(
    scene: &mut Scene,
    index: usize,
    targets: &[(u64, usize)],
    duration: u64,
) -> Result<()> {
    let actor = &scene.layers[index];
    let [x, y] = actor.center.unwrap();
    let scale = actor.scale.unwrap_or(1.);
    scalar(2, scale)?;
    let mut points = Vec::new();
    for &(at, k) in targets {
        let other = &scene.layers[k];
        let [tx, ty] = other.center.unwrap();
        points.push((
            at,
            [
                (tx - x) / scale,
                (ty - y - 120. * other.scale.unwrap_or(1.)) / scale,
            ],
        ));
    }
    let samples = duration.div_ceil(50).min(128);
    let mut gaze = Vec::new();
    let crossing = scene
        .blocking
        .iter()
        .any(|m| m.kind == "crosses" || m.routed());
    if crossing {
        points.clear();
    }
    for step in 0..=samples {
        let t = step * duration / samples;
        let n = targets
            .partition_point(|(at, _)| *at <= t)
            .saturating_sub(1);
        let target = &scene.layers[targets[n].1];
        let [px, py] = motion::sample(actor, t as f64, [x, y]);
        let [tx, ty] = motion::sample(target, t as f64, target.center.unwrap());
        if crossing
            && (points.is_empty()
                || ((tx - px).abs() > 1.
                    && points.last().unwrap().1[0].signum() != (tx - px).signum()))
        {
            points.push((t, [tx - px, ty - py]));
        }
        gaze.push([
            (tx - px) / scale,
            (ty - py - 120. * target.scale.unwrap_or(1.)) / scale,
        ]);
    }
    let l = &mut scene.layers[index];
    l.drive.gaze = gaze;
    let facing = |dx: f64| if dx > 0. { Head::Right } else { Head::Left };
    l.head = Some(facing(points[0].1[0]));
    for (idx, pair) in points.windows(2).enumerate() {
        let (at, p) = pair[1];
        let old = pair[0].1[0];
        if old.signum() == p[0].signum() || at >= duration {
            continue;
        }
        let limit = points.get(idx + 2).map_or(duration, |&(next_at, _)| {
            next_at.saturating_sub(1).min(duration)
        });
        let end_t = (at + 160).min(limit);
        if end_t <= at {
            continue;
        }
        for (t, dx) in [(at, old), (end_t, p[0])] {
            let head = Some(facing(dx));
            let time = t as f64 / 1000.;
            match l.beats.binary_search_by(|b| b.at.total_cmp(&time)) {
                Ok(n) => l.beats[n].head = head,
                Err(n) => l.beats.insert(
                    n,
                    Beat {
                        at: time,
                        head,
                        pose: None,
                    },
                ),
            }
        }
    }
    Ok(())
}
