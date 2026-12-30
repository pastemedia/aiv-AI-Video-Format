//! Compile a center-to-center route into ordinary position and joint tracks.
// Work in the unscaled rig's coordinates. A straight leg spans 60 + 65 px.
pub(super) mod ensemble;
pub(super) mod inventory;
pub(super) mod navigation;
use super::*;
use rig::human::views::{Facing, Turn};
use std::f64::consts::PI;
type Point = [f64; 2];

#[derive(Clone, Copy, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Action {
    Walk,
    Run,
    Jump,
    Stairs,
    Climb,
    Crouch,
    Sit,
    Stand,
}
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Move {
    action: Action,
    at: f64,
    to: Option<Point>,
    height: Option<f64>,
    steps: Option<u8>,
}
#[derive(Clone, Copy, Default)]
pub(super) struct Frame {
    at: f64,
    legs: [Point; 2],
    arms: [Point; 2],
    tilt: f64,
}
#[derive(Clone, Copy, Default)]
struct Sample {
    root: Point,      // chest displacement from the last standing position
    feet: [Point; 2], // ankle displacements from the same origin
    arms: [Point; 2],
    tilt: f64,
}
fn smooth(t: f64) -> f64 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}
fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}
fn blend(a: Point, b: Point, t: f64) -> Point {
    [lerp(a[0], b[0], t), lerp(a[1], b[1], t)]
}
fn solve(x: f64, y: f64, bend: f64) -> Point {
    let knee = ((x * x + y * y - 60. * 60. - 65. * 65.) / (2. * 60. * 65.))
        .clamp(-1., 1.)
        .acos()
        * bend;
    let hip = (-x).atan2(y) - (65. * knee.sin()).atan2(60. + 65. * knee.cos());
    [hip.to_degrees(), knee.to_degrees()]
}
fn posture(action: Action, dir: f64) -> Sample {
    let mut p = Sample::default();
    match action {
        Action::Sit => {
            p.root = [-58. * dir, 60.];
            p.arms = [[-32. * dir, -28. * dir]; 2];
        }
        Action::Crouch => {
            p.root = [-12. * dir, 52.];
            p.arms = [[-52. * dir, 18. * dir]; 2];
            p.tilt = 14. * dir;
        }
        _ => {}
    }
    p
}
impl Sample {
    fn mix(self, b: Self, t: f64) -> Self {
        Self {
            root: blend(self.root, b.root, t),
            feet: std::array::from_fn(|i| blend(self.feet[i], b.feet[i], t)),
            arms: std::array::from_fn(|i| blend(self.arms[i], b.arms[i], t)),
            tilt: lerp(self.tilt, b.tilt, t),
        }
    }
    fn emit(self, l: &mut Layer, base: Point, scale: f64, at: u64, dir: f64) {
        let center = std::array::from_fn(|i| base[i] + scale * self.root[i]);
        let legs = self
            .feet
            .map(|[x, y]| solve(x - self.root[0], 125. + y - self.root[1], dir));
        let at = at as f64 / 1000.;
        l.keys.push(Key {
            at,
            center: Some(center),
            ease: Some("linear".into()),
            ..Default::default()
        });
        l.stride_frames.push(Frame {
            at,
            legs,
            arms: self.arms,
            tilt: self.tilt,
        });
    }
}
fn jump(t: f64, end: Point, h: f64, dir: f64) -> Sample {
    let u = ((t - 0.15) / 0.7).clamp(0., 1.);
    let arc = 4. * u * (1. - u);
    let dip = if t < 0.15 {
        smooth(t / 0.15)
    } else if t > 0.85 {
        smooth((1. - t) / 0.15)
    } else {
        (1. - arc).powi(4)
    };
    let root = [end[0] * u, end[1] * u - h * arc + 26. * dip];
    let mut p = Sample {
        root,
        tilt: dir * (10. * dip - 5. * arc),
        ..Default::default()
    };
    for (i, side) in [-1., 1.].into_iter().enumerate() {
        p.feet[i] = [
            root[0] + side * dir * 37. * arc,
            root[1] - 26. * dip - (30. + side * 12.) * arc,
        ];
        p.arms[i] = [
            dir * (30. * dip - (98. + side * 41.) * arc),
            -dir * 24. * arc,
        ];
    }
    p
}
// Transfer one foot per beat. First and last beats bring both feet
// together. Between beats the support foot stays on its world-space tread.
fn step(action: Action, end: Point, n: usize, t: f64, dir: f64) -> Sample {
    let beat = t * (n + 1) as f64;
    let k = (beat.floor() as usize).min(n);
    let u = beat - k as f64;
    let point = |j: usize| end.map(|v| v * j.min(n) as f64 / n as f64);
    let support = point(k);
    let a = point(k.saturating_sub(1));
    let b = point(k + 1);
    let swing = k % 2;
    let lift = (PI * u).sin().powi(2);
    let mut foot = blend(a, b, smooth(u));
    if action == Action::Stairs {
        // Lift before moving forward on ascent, lower after clearing on descent.
        foot[0] = lerp(a[0], b[0], smooth((u - 0.2) / 0.6));
        foot[1] = lerp(
            a[1],
            b[1],
            smooth(if b[1] < a[1] {
                u / 0.45
            } else {
                (u - 0.55) / 0.45
            }),
        );
    }
    let running = action == Action::Run;
    let climbing = action == Action::Climb;
    foot[1] -= lift
        * if running {
            49.
        } else if climbing {
            9.
        } else {
            20.
        };
    let mut p = Sample {
        feet: [support; 2],
        ..Default::default()
    };
    p.feet[swing] = foot;
    let progress = ((beat - 0.5) / n as f64).clamp(0., 1.);
    p.root = end.map(|v| v * progress);
    // Lower the pelvis only as far as required to keep both legs in reach.
    for [x, y] in p.feet {
        let dx = x - p.root[0];
        p.root[1] = p.root[1].max(y + 125. - (125. * 125. - dx * dx).max(0.).sqrt());
    }
    let weight = smooth(beat.min(n as f64 + 1. - beat));
    if running {
        // The support leg carries the body at mid-stance. Both feet leave
        // the ground briefly as the runner changes support legs.
        let flight = 16. * weight * smooth(1. - 4. * u.min(1. - u));
        p.root[1] -= flight;
        for f in &mut p.feet {
            f[1] -= flight;
        }
    } else {
        p.root[1] += weight * (2. + 3. * (1. - lift));
    }
    p.tilt = dir
        * weight
        * if running {
            12.
        } else if climbing {
            0.
        } else {
            4.
        };
    for (i, side) in [-1., 1.].into_iter().enumerate() {
        let swing = side * (PI * beat).cos();
        p.arms[i] = if climbing {
            [
                side * weight * (-148. - 27. * swing),
                side * weight * (-23. + 18. * swing),
            ]
        } else {
            [
                dir * weight
                    * (swing * if running { 48. } else { 26. } + if running { 24. } else { 0. }),
                -dir * weight * if running { 76. } else { 18. },
            ]
        };
    }
    p
}
pub(super) fn prepare(l: &mut Layer, duration: u64) -> Result<()> {
    let moves = l.moves.take().unwrap();
    ensure!((1..=16).contains(&moves.len()), "use 1–16 moves");
    ensure!(
        l.keys.is_empty()
            && l.walk_path.is_none()
            && l.action.is_none()
            && l.pose.is_none()
            && l.beats.is_empty()
            && l.head.is_none()
            && l.turns.is_empty()
            && l.reach.is_none()
            && l.parent.is_none()
            && l.rotation.unwrap_or_default() == 0.
            && l.delay.is_none(),
        "moves replace root keys, actions, turns, poses, reach and walkPath"
    );
    let mut base = l.center.context("moves require a starting center")?;
    let scale = l.scale.unwrap_or(1.);
    scalar(2, scale)?;
    let auto = matches!(l.facing, None | Some(Facing::Auto));
    let mut start = 0;
    let mut held = Sample::default();
    let mut dir = if matches!(l.facing, Some(Facing::Left | Facing::ThreeLeft)) {
        -1.
    } else {
        1.
    };
    l.natural = false;
    let mut current = l.facing;
    if let Some((side, drop)) = l.initial_seat {
        held = posture(Action::Sit, side);
        held.root[1] = drop;
        held.emit(l, base, scale, 0, side);
        l.center = l.keys.pop().unwrap().center;
        current = Some(if side < 0. {
            Facing::Left
        } else {
            Facing::Right
        });
        l.facing = current;
    }
    for m in moves {
        let end = ms(m.at)?;
        ensure!(
            end >= start + 120 && end <= duration,
            "move arrivals must be at least 0.12s apart and fit the layer"
        );
        let action = m.action;
        let stepping = matches!(
            action,
            Action::Walk | Action::Run | Action::Stairs | Action::Climb
        );
        ensure!(
            action == Action::Jump || m.height.is_none(),
            "height needs jump"
        );
        ensure!(
            stepping || m.steps.is_none(),
            "steps need walk, run, stairs or climb"
        );
        ensure!(
            action == Action::Jump || stepping == m.to.is_some(),
            "provide to for travel only"
        );
        let dest = m.to.unwrap_or(base);
        pair(dest)?;
        let delta = [(dest[0] - base[0]) / scale, (dest[1] - base[1]) / scale];
        let [dx, dy] = delta;
        let height = m.height.unwrap_or(90. * scale) / scale;
        ensure!(
            (1.0..=1000.).contains(&height),
            "jump height must be 1–1000 local pixels"
        );
        if auto {
            let target = if action == Action::Climb {
                Facing::Back
            } else if dx < 0. {
                Facing::Left
            } else if dx > 0. {
                Facing::Right
            } else {
                current
                    .filter(|f| *f != Facing::Auto)
                    .unwrap_or(Facing::Right)
            };
            if start == 0 && l.initial_seat.is_none() {
                l.facing = Some(target);
            } else if let Some(old) = current
                && old != target
            {
                // Hold the old angle through the previous move. Turn only at
                // the corner, without changing the route or dialogue timing.
                let sec = |ms: u64| ms as f64 / 1000.;
                if start > 0 {
                    l.turns.push(Turn {
                        at: sec(start),
                        facing: old,
                    });
                }
                l.turns.push(Turn {
                    at: sec(start + 240.min((end - start) / 2)),
                    facing: target,
                });
            }
            current = Some(target);
            dir = if target == Facing::Left { -1. } else { 1. };
        }
        let mut goal = posture(action, dir);
        if action == Action::Sit
            && let Some(drop) = l.seat_drop
        {
            goal.root[1] = drop;
        }
        let standing = held.root == [0., 0.];
        let travel = stepping || action == Action::Jump;
        let rise = if travel && !standing { 4 } else { 0 };
        let (steps, count) = if stepping {
            ensure!(
                dx != 0. || dy != 0.,
                "moving steps require a destination different from center"
            );
            ensure!(
                action != Action::Climb || (dx == 0. && dy != 0.),
                "climb needs a vertical destination"
            );
            ensure!(
                action != Action::Stairs || (dx != 0. && dy != 0.),
                "stairs need horizontal and vertical travel"
            );
            let stride = if action == Action::Run { 80. } else { 48. };
            let n = m
                .steps
                .map(usize::from)
                .unwrap_or_else(|| (dx.abs() / stride).max(dy.abs() / 32.).ceil() as usize);
            ensure!(
                (1..=20).contains(&n) && dx.abs() <= 96. * n as f64 && dy.abs() <= 44. * n as f64,
                "use 1–20 steps, up to 96 across and 44 high per step at scale 1"
            );
            (n, (n + 1) * 4)
        } else if action == Action::Jump {
            (0, 20)
        } else {
            (0, 6)
        };
        let samples = count + rise;
        ensure!(
            l.keys.len() + samples <= 128,
            "moves exceed 128 samples, shorten the sequence"
        );
        for j in 1..=samples {
            let at = start + (end - start) * j as u64 / samples as u64;
            let p = if j <= rise {
                held.mix(Sample::default(), smooth(j as f64 / rise as f64))
            } else {
                let t = (j - rise) as f64 / count as f64;
                if stepping {
                    step(action, delta, steps, t, dir)
                } else if action == Action::Jump {
                    jump(t, delta, height, dir)
                } else {
                    held.mix(goal, smooth(t))
                }
            };
            p.emit(l, base, scale, at, dir);
        }
        held = goal;
        base = dest;
        start = end;
    }
    Ok(())
}

pub(super) fn animate(actor: &Layer, parts: &mut [Layer], extra: &mut [Layer]) {
    if actor.stride_frames.is_empty() {
        return;
    }
    for p in parts.iter_mut().chain(extra) {
        let id = p.id.as_deref().unwrap();
        let index = usize::from(id.starts_with("right"));
        // Keep the ankle at the end of the shin. A sideways offset here
        // would rotate with the knee and slide a planted foot.
        if matches!(id, "leftFoot" | "rightFoot") {
            p.center = Some([0., 65.]);
        }
        let angle = |f: &Frame| match id {
            "leftArm" | "rightArm" => Some(f.arms[index][0]),
            "leftForearm" | "rightForearm" => Some(f.arms[index][1]),
            "leftLeg" | "rightLeg" => Some(f.legs[index][0]),
            "leftShin" | "rightShin" => Some(f.legs[index][1]),
            "body" => Some(f.tilt),
            "head" => Some(f.tilt * 0.45),
            _ => None,
        };
        if angle(&Frame::default()).is_none() {
            continue;
        }
        p.rotation = actor
            .stride_frames
            .first()
            .filter(|f| f.at == 0.)
            .and_then(angle)
            .or(Some(0.));
        p.keys = actor
            .stride_frames
            .iter()
            .filter(|f| f.at > 0.)
            .map(|f| Key {
                at: f.at,
                rotation: angle(f),
                ease: Some("linear".into()),
                ..Default::default()
            })
            .collect();
    }
}
pub(super) fn carry(l: &mut Layer) {
    if let Some(mut f) = l.stride_frames.pop() {
        if let Some(turn) = l.turns.pop() {
            l.facing = Some(turn.facing);
            l.turns.clear();
        }
        l.stride_frames.clear();
        f.at = 0.;
        l.stride_frames.push(f);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn planted_leg_reconstructs_world_contact() {
        for (action, end) in [
            (Action::Stairs, [240., -144.]),
            (Action::Stairs, [-240., 144.]),
            (Action::Walk, [160., 40.]),
            (Action::Climb, [0., -140.]),
        ] {
            for beat in 0..5 {
                for sub in 0..4 {
                    let t = (beat as f64 + sub as f64 / 4.) / 5.;
                    let p = step(action, end, 4, t, 1.);
                    let foot = p.feet[1 - beat % 2];
                    let contact = end.map(|v| v * beat as f64 / 4.);
                    assert_eq!(foot, contact);
                    let [a, b] = solve(foot[0] - p.root[0], 125. + foot[1] - p.root[1], 1.)
                        .map(f64::to_radians);
                    let x = p.root[0] - 60. * a.sin() - 65. * (a + b).sin();
                    let y = p.root[1] + 60. * a.cos() + 65. * (a + b).cos() - 125.;
                    assert!((x - contact[0]).hypot(y - contact[1]) < 0.0001);
                }
            }
        }
    }
    #[test]
    fn running_has_support_and_flight_and_jump_reaches_apex() {
        let grounded = step(Action::Run, [320., 0.], 4, 0.5, 1.);
        assert_eq!(grounded.feet[1][1], 0.);
        let airborne = step(Action::Run, [320., 0.], 4, 0.4, 1.);
        assert!(airborne.feet.iter().all(|foot| foot[1] < 0.));
        assert_eq!(jump(0.5, [200., 0.], 120., 1.).root, [100., -120.]);
    }
}
