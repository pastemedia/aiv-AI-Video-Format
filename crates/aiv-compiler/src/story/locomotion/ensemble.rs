//! Coordinate a cast on one shared clock in unscaled human rig units.
use super::*;
pub(in crate::story) mod sequence;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::story) struct Plan {
    cast: Vec<String>,
    action: Cue,
    object: Option<String>,
    direction: Option<Direction>,
}
#[derive(Deserialize, Copy, Clone, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Cue {
    Talk,
    Handshake,
    Hug,
    Pass,
    Walk,
}
#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Direction {
    Left,
    Right,
}

const SAMPLES: u64 = 64;

fn take_object(s: &mut Scene, id: &str) -> Result<Layer> {
    let index = s
        .layers
        .iter()
        .position(|l| l.id.as_deref() == Some(id))
        .context("unknown pass object")?;
    let mut l = s.layers.remove(index);
    ensure!(
        matches!(
            l.kind.as_str(),
            "rect"
                | "circle"
                | "ellipse"
                | "image"
                | "prop"
                | "star"
                | "diamond"
                | "pill"
                | "hexagon"
                | "triangle"
        ) && l.keys.is_empty()
            && l.body.is_none()
            && l.parent.is_none()
            && l.count.unwrap_or(1) == 1
            && l.start.is_none()
            && l.end.is_none()
            && !l.fixed
            && l.path.is_none()
            && l.preset.is_none()
            && l.z.is_none()
            && l.delay.is_none()
            && l.beat.is_none()
            && l.parallax.is_none()
            && l.surface.is_none(),
        "pass needs a single static object"
    );
    // Keep the parcel in front of both generated characters.
    l.depth = l.depth.max(0);
    Ok(l)
}
fn register(characters: &mut Vec<motion::Character>, s: &Scene, cast: &[String]) -> Result<()> {
    let mut seen = BTreeSet::new();
    for (slot, id) in cast.iter().enumerate() {
        name(Some(id), "", 0)?;
        ensure!(
            seen.insert(id) && !s.layers.iter().any(|l| l.id.as_ref() == Some(id)),
            "duplicate ensemble actor {id}"
        );
        if let Some(c) = characters.iter().find(|c| c.id == *id) {
            ensure!(c.human.is_some(), "ensemble requires human characters");
        } else {
            ensure!(characters.len() < 128, "maximum 128 character definitions");
            characters.push(motion::Character::performer(id.clone(), slot));
        }
    }
    Ok(())
}
pub(in crate::story) fn prepare(story: &mut Story, size: [u32; 2]) -> Result<()> {
    let mut total = 0;
    sequence::initial_positions(&mut story.scenes);
    let mut memory = None;
    for (i, s) in story.scenes.iter_mut().enumerate() {
        if let Some(plan) = s.sequence.take() {
            memory = Some(
                plan.stage(&mut story.characters, s, size, memory.take())
                    .with_context(|| format!("scenes[{i}].sequence"))?,
            );
            total += memory.as_ref().unwrap().len();
            ensure!(total <= 256, "maximum 256 ensemble actors");
            continue;
        }
        memory = None;
        let Some(plan) = s.ensemble.take() else {
            continue;
        };
        let n = plan.cast.len();
        total += n;
        ensure!(
            total <= 256 && (2..=6).contains(&n) && (plan.action == Cue::Walk || n == 2),
            "ensemble needs two actors or 2–6 for walk, maximum 256 across scenes"
        );
        ensure!(
            s.choreography.is_none() && s.layout.is_none(),
            "ensemble controls staging, omit layout and choreography"
        );
        ensure!(
            (plan.action == Cue::Pass) == plan.object.is_some(),
            "provide object only for ensemble pass"
        );
        ensure!(
            plan.action == Cue::Walk || plan.direction.is_none(),
            "ensemble direction requires walk"
        );
        register(&mut story.characters, s, &plan.cast)?;
        plan.stage(s, size)
            .with_context(|| format!("scenes[{i}].ensemble"))?;
    }
    Ok(())
}

// Keep both hands on the same point during the change of ownership.
fn parcel(t: f64) -> Point {
    let x = if t < 0.5 {
        -50. * (1. - smooth((t - 0.12) / 0.32))
    } else {
        50. * smooth((t - 0.56) / 0.32)
    };
    [x, 18. + 0.36 * x.abs()]
}

// A profile brings each shoulder 52 units closer to the centerline.
// The nearer sleeve is the one drawn above the torso in human/views.
fn reach(p: &mut Sample, dir: f64, [x, y]: Point, weight: f64) {
    let near = usize::from(dir < 0.);
    let angles = motion::solve([dir * (x + 10.), y + 26.], dir);
    p.arms[near] = blend(p.arms[near], angles, weight);
}

impl Plan {
    fn stage(&self, s: &mut Scene, size: [u32; 2]) -> Result<()> {
        let duration = ms(s.duration)?;
        ensure!(
            duration >= 1000,
            "allow at least one second for an ensemble"
        );
        let [w, h] = size.map(f64::from);
        let floor = s.floor.unwrap_or(h * 0.83);
        let walking = self.action == Cue::Walk;
        // Fixed order and a shared displacement prevent overtaking and overlap.
        let span = (self.cast.len() - 1) as f64 * 225.;
        let width = if walking { span + 620. } else { 880. };
        let scale = (w / width).min(floor / 450.);
        scalar(2, scale)?;
        let mid = w / 2.;
        let y = floor - 190. * scale;
        let gap = match self.action {
            Cue::Talk => 170.,
            Cue::Hug => 68.,
            Cue::Pass | Cue::Handshake => 108.,
            Cue::Walk => 0.,
        };
        if matches!(self.action, Cue::Pass | Cue::Handshake) {
            let start = if self.action == Cue::Handshake {
                duration * 3 / 8
            } else {
                duration / 4
            };
            s.cuts.push((
                start,
                rig::coverage::Shot::Detail([mid, y + 20. * scale], scale),
            ));
            s.cuts.push((duration * 7 / 8, rig::coverage::Shot::Wide));
        }
        let time = |k| (duration * k / SAMPLES) as f64 / 1000.;
        let object = if let Some(id) = &self.object {
            let mut l = take_object(s, id)?;
            for k in 0..=SAMPLES {
                let [x, dy] = parcel(k as f64 / SAMPLES as f64);
                let center = Some([mid + x * scale, y + dy * scale]);
                if k == 0 {
                    l.center = center
                } else {
                    l.keys.push(Key {
                        at: time(k),
                        center,
                        ease: Some("linear".into()),
                        ..Default::default()
                    });
                }
            }
            Some(l)
        } else {
            None
        };
        for (i, id) in self.cast.iter().enumerate() {
            let dir = if walking {
                if matches!(self.direction, Some(Direction::Left)) {
                    -1.
                } else {
                    1.
                }
            } else if i == 0 {
                1.
            } else {
                -1.
            };
            let travel = match self.action {
                Cue::Walk => 360.,
                Cue::Talk | Cue::Pass => 0.,
                Cue::Handshake | Cue::Hug => 192.,
            };
            let x = if walking {
                225. * i as f64 - span / 2. - dir * travel / 2.
            } else {
                -dir * (gap + travel)
            };
            let base = [mid + x * scale, y];
            let mut actor = Layer {
                kind: "character".into(),
                id: Some(id.clone()),
                character: Some(id.clone()),
                center: Some(base),
                scale: Some(scale),
                facing: Some(if dir > 0. {
                    Facing::Right
                } else {
                    Facing::Left
                }),
                expression: Some("happy".into()),
                look_at: (!walking).then(|| motion::Target::Eyes(self.cast[1 - i].clone())),
                ..Default::default()
            };
            for k in 0..=SAMPLES {
                let t = k as f64 / SAMPLES as f64;
                let mut p = if walking {
                    step(Action::Walk, [dir * travel, 0.], 8, t, dir)
                } else if travel > 0. {
                    step(
                        Action::Walk,
                        [dir * travel, 0.],
                        4,
                        (t / 0.375).min(1.),
                        dir,
                    )
                } else {
                    Sample::default()
                };
                match self.action {
                    Cue::Handshake => {
                        let grip =
                            smooth((t - 0.375) / 0.125) * (1. - smooth((t - 0.8125) / 0.15625));
                        let wave = ((t - 0.5) / 0.3125).clamp(0., 1.);
                        reach(&mut p, dir, [gap, 23. + 10. * (wave * 4. * PI).sin()], grip);
                    }
                    Cue::Hug => {
                        let hold = smooth((t - 0.25) / 0.25) * (1. - smooth((t - 0.84) / 0.16));
                        reach(&mut p, dir, [117., if i == 0 { -15. } else { 18. }], hold);
                        p.arms[usize::from(dir > 0.)] = blend(
                            p.arms[usize::from(dir > 0.)],
                            [-dir * 64., -dir * 48.],
                            hold,
                        );
                    }
                    Cue::Pass => {
                        let [ox, oy] = parcel(t);
                        let hold = if i == 0 {
                            1. - smooth((t - 0.56) / 0.18)
                        } else {
                            smooth((t - 0.26) / 0.18)
                        };
                        reach(&mut p, dir, [gap + dir * ox, oy], hold);
                    }
                    Cue::Talk => {
                        let u = (2. * t - i as f64).clamp(0., 1.);
                        let gesture = (u * PI).sin().powi(2);
                        reach(&mut p, dir, [94., 12. + 14. * (4. * PI * u).sin()], gesture);
                        p.tilt = dir * 4. * (t * 4. * PI).sin();
                    }
                    Cue::Walk => {}
                }
                if k == 0 {
                    actor.stride_frames.push(Frame {
                        arms: p.arms,
                        ..Default::default()
                    })
                } else {
                    p.emit(&mut actor, base, scale, duration * k / SAMPLES, dir)
                }
            }
            s.layers.push(actor);
        }
        if let Some(l) = object {
            s.layers.push(l)
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn both_wrists_meet_during_transfer() {
        for dir in [-1., 1.] {
            for k in 0..=SAMPLES {
                let t = k as f64 / SAMPLES as f64;
                if (dir > 0. && t > 0.56) || (dir < 0. && t < 0.44) {
                    continue;
                }
                let [x, y] = parcel(t);
                let mut p = Sample::default();
                reach(&mut p, dir, [108. + dir * x, y], 1.);
                let [a, b] = p.arms[usize::from(dir < 0.)].map(f64::to_radians);
                let wrist = [
                    -118. * dir - 60. * a.sin() - 76. * (a + b).sin(),
                    -26. + 60. * a.cos() + 76. * (a + b).cos(),
                ];
                assert!((wrist[0] - x).hypot(wrist[1] - y) < 1e-6);
            }
        }
    }
    #[test]
    fn formation_keeps_order_in_both_directions() {
        for direction in ["left", "right"] {
            let mut scene:Scene=serde_json::from_str(&format!(r#"{{"duration":3,"ensemble":{{"action":"walk","direction":"{direction}","cast":["A","B","C","D","E","F"]}}}}"#)).unwrap();
            scene
                .ensemble
                .take()
                .unwrap()
                .stage(&mut scene, [720, 1280])
                .unwrap();
            for pair in scene.layers.windows(2) {
                let scale = pair[0].scale.unwrap();
                for (a, b) in pair[0].keys.iter().zip(&pair[1].keys) {
                    assert!(b.center.unwrap()[0] - a.center.unwrap()[0] >= 224. * scale);
                }
                let dx =
                    pair[0].keys.last().unwrap().center.unwrap()[0] - pair[0].center.unwrap()[0];
                assert_eq!(dx < 0., direction == "left");
            }
        }
    }
}
