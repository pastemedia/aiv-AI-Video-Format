//! Plan shots on the resolved dialogue clock, then bake ordinary camera keys.
use super::*;
mod sequence;
pub(super) use sequence::Sequence;
pub(in crate::story) use sequence::direct;

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Pace {
    Calm,
    Balanced,
    Brisk,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::story) enum Shot {
    Wide,
    Group,
    Face(usize, bool), // layer index, tighter reaction framing
    Detail([f64; 2], f64),
}
use Shot::*;

impl Shot {
    fn priority(self) -> u8 {
        match self {
            Wide | Group => 0,
            Face(_, false) => 1,
            Face(_, true) => 2,
            Detail(..) => 3,
        }
    }

    fn view(self, scene: &Scene, canvas: [f64; 2], t: u64) -> ([f64; 2], f64) {
        let middle = canvas.map(|d| d / 2.);
        let (mut center, scale, height, width) = match self {
            Wide => return (middle, 1.),
            Group => {
                let mut lo = canvas;
                let mut hi = [0_f64; 2];
                for l in scene.layers.iter().filter(|l| l.kind == "character") {
                    let p = motion::sample(l, t as f64, middle);
                    let k = l.scale.unwrap_or(1.);
                    for j in 0..2 {
                        lo[j] = lo[j].min(p[j] - [210., 252.][j] * k);
                        hi[j] = hi[j].max(p[j] + [210., 240.][j] * k);
                    }
                }
                (
                    [(lo[0] + hi[0]) / 2., (lo[1] + hi[1]) / 2.],
                    1.,
                    hi[1] - lo[1],
                    hi[0] - lo[0],
                )
            }
            Detail(center, scale) => (center, scale, 163., 258.),
            Face(i, reaction) => {
                let actor = &scene.layers[i];
                let scale = actor.scale.unwrap_or(1.);
                let [x, y] = motion::sample(actor, t as f64, middle);
                // Leave looking room on the side facing the other speaker.
                let lead = (middle[0] - x).clamp(-22. * scale, 22. * scale);
                let (height, up, width) = if reaction {
                    (221., 108., 194.)
                } else {
                    (310., 76., 245.)
                };
                ([x + lead, y - up * scale], scale, height, width)
            }
        };
        let zoom = (canvas[1] / height).min(canvas[0] / width) / scale;
        let zoom = zoom.clamp(1., 8.);
        for (v, d) in center.iter_mut().zip(canvas) {
            let half = d / (2. * zoom);
            *v = v.clamp(half, d - half);
        }
        (center, zoom)
    }
}

fn intense(name: &str) -> bool {
    matches!(name, "surprised" | "sad" | "angry" | "laugh" | "curious")
}

pub(in crate::story) fn prepare(
    scene: &mut Scene,
    size: [u32; 2],
    lines: &[(u64, u64, usize)],
) -> Result<()> {
    let Some(camera) = scene.camera.as_ref() else {
        return Ok(());
    };
    if camera.shots.is_some() {
        ensure!(
            camera.auto.is_none()
                && camera.keys.is_empty()
                && camera.center.is_none()
                && camera.frame.is_none()
                && camera.follow.is_none()
                && camera.zoom.is_none()
                && camera.offset.is_none()
                && camera.padding.is_none()
                && camera.rotation.is_none()
                && scene.lens.is_none(),
            "camera.shots replaces other camera and lens controls"
        );
        return Ok(());
    }
    let Some(pace) = camera.auto else {
        return Ok(());
    };
    ensure!(
        camera.keys.is_empty()
            && camera.center.is_none()
            && camera.frame.is_none()
            && camera.follow.is_none()
            && camera.zoom.is_none()
            && camera.offset.is_none()
            && camera.padding.is_none()
            && camera.rotation.is_none()
            && scene.lens.is_none(),
        "camera.auto replaces other camera and lens controls"
    );
    let hold = match pace {
        Pace::Calm => 1400,
        Pace::Balanced => 900,
        Pace::Brisk => 500,
    };
    let duration = ms(scene.duration)?;
    let mut cues = std::mem::take(&mut scene.cuts);
    let staged = cues.len();
    let mut actors = vec![];
    for (i, l) in scene
        .layers
        .iter()
        .enumerate()
        .filter(|(_, l)| l.kind == "character")
    {
        ensure!(
            actors.len() < 16
                && l.count.unwrap_or(1) == 1
                && l.parent.is_none()
                && !l.fixed
                && l.parallax.unwrap_or(1.) == 1.
                && l.rotation.unwrap_or(0.) == 0.
                && l.expressions.len() <= 128
                && l.keys.len() <= 128
                && l.keys
                    .iter()
                    .all(|k| k.scale.is_none() && k.rotation.is_none())
                && ms(l.start.unwrap_or(0.))? == 0
                && ms(l.end.unwrap_or(scene.duration))? == duration,
            "camera.auto needs 1–16 full-scene character roots with constant scale and no rotation"
        );
        scalar(2, l.scale.unwrap_or(1.))?;
        actors.push(i);
        for e in &l.expressions {
            if intense(&e.name) {
                let at = ms(e.at)?;
                cues.push((at.max(hold), Face(i, true)));
                cues.push((at.max(hold) + hold * 3 / 2, Wide));
            }
        }
    }
    ensure!(!actors.is_empty(), "camera.auto needs a character");
    // Several listeners may react simultaneously. Prioritize the speaking
    // actor and scheduled wide shots over incidental reaction close-ups.
    if actors.len() > 2 && !lines.is_empty() {
        cues.truncate(staged);
    }
    for (j, &(at, end, i)) in lines.iter().enumerate() {
        let actor = &scene.layers[i];
        let mut mood = actor.expression.as_deref().unwrap_or("neutral");
        for e in &actor.expressions {
            if ms(e.at)? <= at {
                mood = &e.name;
            }
        }
        let start = at.max(hold);
        if end >= start + hold / 2 {
            cues.push((start, Face(i, intense(mood))));
        }
        // In a two-person exchange a substantial pause belongs to the listener.
        let next = lines.get(j + 1).map_or(duration, |line| line.0);
        // A scripted entrance or departure needs the full frame. Do not
        // cut to a listener just before the actors start moving.
        let moving = cues[..staged]
            .iter()
            .any(|&(t, shot)| shot == Wide && (end..end + hold).contains(&t));
        if next >= end + hold && !moving {
            if actors.len() == 2 {
                let listener = if actors[0] == i { actors[1] } else { actors[0] };
                cues.push((end, Face(listener, true)));
                if next >= end + hold * 3 {
                    cues.push((end + hold * 2, Wide));
                }
            } else {
                cues.push((end, Wide));
            }
        }
    }
    if cues.is_empty() && lines.is_empty() && actors.len() == 1 {
        let i = actors[0];
        cues.push((
            hold,
            Face(
                i,
                scene.layers[i].expression.as_deref().is_some_and(intense),
            ),
        ));
    }
    let shots = select(cues, hold, duration);
    bake(scene, size, duration, &shots)
}

fn bake(scene: &mut Scene, size: [u32; 2], duration: u64, shots: &[(u64, Shot)]) -> Result<()> {
    let canvas = size.map(f64::from);
    let (center, zoom) = shots[0].1.view(scene, canvas, 0);
    let mut baked = Camera::shot(center, zoom, None);
    // Spend spare keys on following moving speakers, while keeping both
    // ends of every cut within the 128-key camera track limit.
    let faces = shots
        .iter()
        .filter(|(_, shot)| matches!(shot, Face(..) | Group))
        .count()
        .max(1);
    let budget = 1 + (128 - 2 * shots.len()) / faces;
    for (j, &(at, shot)) in shots.iter().enumerate() {
        // A one-millisecond transition keeps cuts sharp without a new wire opcode.
        let end = shots.get(j + 1).map_or(duration, |next| next.0 - 1);
        let moving = match shot {
            Group => true,
            Face(i, _) => scene.layers[i]
                .keys
                .iter()
                .any(|k| k.center.is_some_and(|c| Some(c) != scene.layers[i].center)),
            _ => false,
        };
        let samples = if moving {
            (end - at).div_ceil(100).clamp(1, budget as u64)
        } else {
            1
        };
        for k in 0..=samples {
            let t = at + (end - at) * k / samples;
            if t == 0 {
                continue;
            }
            let (center, zoom) = shot.view(scene, canvas, t);
            baked.keys.push(CameraKey {
                at: seconds(t),
                center: Some(center),
                zoom: Some(zoom),
                rotation: None,
                ease: Some("linear".into()),
            });
        }
    }
    scene.camera = Some(baked);
    Ok(())
}

fn select(mut cues: Vec<(u64, Shot)>, hold: u64, duration: u64) -> Vec<(u64, Shot)> {
    cues.sort_by_key(|(at, shot)| (*at, std::cmp::Reverse(shot.priority())));
    let mut shots = vec![(0, Wide)];
    for (i, &(at, shot)) in cues.iter().enumerate() {
        if at + hold > duration || shots.len() >= 32 {
            break;
        }
        let (last, previous) = *shots.last().unwrap();
        if previous == shot || at < last + hold {
            continue;
        }
        // Skip short resets before a more important cue, e.g. a surprised
        // expression immediately after a handoff.
        if cues[i + 1..]
            .iter()
            .take_while(|(t, _)| *t < at + hold && *t + hold <= duration)
            .any(|(_, next)| next.priority() > shot.priority())
        {
            continue;
        }
        shots.push((at, shot));
    }
    shots
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pacing_protects_the_opening_and_gives_contacts_priority() {
        let detail = Detail([500., 300.], 1.);
        let cues = vec![
            (400, Face(1, false)),
            (1000, Face(0, false)),
            (1550, detail),
            (1900, Wide),
            (3000, Face(1, true)),
            (3800, Wide),
        ];
        assert_eq!(
            select(cues.clone(), 900, 4000),
            vec![(0, Wide), (1550, detail), (3000, Face(1, true))]
        );
        assert_eq!(select(cues, 500, 4000).len(), 4);
        let dense = (1..=100)
            .map(|i| (i * 500, Face(i as usize % 2, false)))
            .collect();
        assert_eq!(select(dense, 500, 51000).len(), 32);
    }
    #[test]
    fn speaker_listener_and_expression_shots_follow_resolved_timing() {
        let mut scene: Scene =
            serde_json::from_str(r#"{"duration":8,"camera":{"auto":"balanced"}}"#).unwrap();
        for x in [380., 900.] {
            scene.layers.push(Layer {
                kind: "character".into(),
                center: Some([x, 410.]),
                ..Default::default()
            });
        }
        scene.layers[1].expressions.push(Expression {
            at: 5.,
            name: "angry".into(),
        });
        prepare(&mut scene, [1280, 720], &[(1000, 2500, 0), (3900, 6500, 1)]).unwrap();
        let keys = &scene.camera.unwrap().keys;
        let key = |at| keys.iter().find(|k| ms(k.at).unwrap() == at).unwrap();
        assert_eq!(key(999).zoom, Some(1.));
        assert!(key(1000).center.unwrap()[0] < 640.);
        assert!(key(2500).center.unwrap()[0] > 640.);
        assert!(key(2500).zoom > key(1000).zoom);
        assert!(key(5000).zoom > key(3900).zoom);
        assert!(key(6500).center.unwrap()[0] < 640.);
    }
}
