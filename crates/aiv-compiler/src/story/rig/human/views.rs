//! Sample a yaw track into timed SVG drawings and continuous joint offsets.
// All other rig tracks (poses, gestures, dialogue) keep the original clock.
use super::*;

#[derive(Clone, Copy, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(in crate::story) enum Facing {
    Front,
    ThreeLeft,
    ThreeRight,
    Left,
    Right,
    Back,
    Auto,
}
impl Facing {
    fn degrees(self) -> Result<i32> {
        Ok(match self {
            Self::Front => 0,
            Self::ThreeLeft => -45,
            Self::ThreeRight => 45,
            Self::Left => -90,
            Self::Right => 90,
            Self::Back => 180,
            Self::Auto => bail!("auto is only an initial facing"),
        })
    }
}
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::story) struct Turn {
    pub(in crate::story) at: f64,
    pub(in crate::story) facing: Facing,
}

#[derive(Clone, Copy)]
pub(in crate::story::rig) struct View {
    at: u64,
    angle: i32,
}
impl View {
    fn side(self) -> f64 {
        (self.angle as f64).to_radians().sin()
    }
    fn profile(self) -> i8 {
        if self.angle.abs() >= 75 {
            self.angle.signum() as i8
        } else {
            0
        }
    }
}
pub(super) fn bend(views: &[View], t: f64, default: f64) -> f64 {
    let Some(v) = views.iter().min_by_key(|v| v.at.abs_diff(t.round() as u64)) else {
        return default;
    };
    if v.side().abs() > 0.45 {
        v.side().signum()
    } else {
        default
    }
}
fn wrap(angle: i32) -> i32 {
    (angle + 180).rem_euclid(360) - 180
}
fn track(actor: &Layer, duration: u64) -> Result<Vec<View>> {
    let facing = actor.facing.unwrap_or(Facing::Front);
    ensure!(actor.turns.len() <= 16, "maximum 16 turns");
    ensure!(
        actor.head.is_none() && actor.beats.iter().all(|b| b.head.is_none()),
        "choose facing or head cues"
    );
    let mut anchors = vec![];
    if facing == Facing::Auto {
        ensure!(
            actor.turns.is_empty() && actor.action.as_deref() == Some("walk"),
            "auto facing needs walkPath or a keyed walk without turns"
        );
        let mut from = actor
            .center
            .context("auto facing needs a starting position")?;
        let mut prev = 0;
        for k in &actor.keys {
            let Some(to) = k.center else { continue };
            let end = ms(k.at)?;
            ensure!(
                end > prev && end <= duration,
                "auto facing needs increasing walk times"
            );
            let [x, y] = [to[0] - from[0], to[1] - from[1]];
            if x != 0. || y != 0. {
                let angle = if x.abs() < y.abs() * 0.4 {
                    if y < 0. { 180 } else { 0 }
                } else if x.abs() >= y.abs() * 2. {
                    if x < 0. { -90 } else { 90 }
                } else if x < 0. {
                    -45
                } else {
                    45
                };
                if let Some(&(_, old)) = anchors.last() {
                    if old != angle {
                        anchors.push((prev, old));
                        anchors.push((prev + 240.min((end - prev) / 2).max(1), angle));
                    }
                } else {
                    anchors.push((0, angle));
                }
            }
            prev = end;
            from = to;
        }
        ensure!(!anchors.is_empty(), "auto facing needs a moving walk");
    } else {
        anchors.push((0, facing.degrees()?));
        for t in &actor.turns {
            anchors.push((ms(t.at)?, t.facing.degrees()?));
        }
    }
    let mut views = vec![View {
        at: 0,
        angle: anchors[0].1,
    }];
    for pair in anchors.windows(2) {
        let [(start, a), (end, b)] = [pair[0], pair[1]];
        ensure!(
            end > start && end <= duration,
            "turn times must increase inside visible duration"
        );
        let delta = if (b - a).abs() == 180 {
            b - a
        } else {
            wrap(b - a)
        };
        let n = (delta.unsigned_abs() / 15).max(1);
        ensure!(
            end - start >= u64::from(n) * 2,
            "turn too short for angular steps"
        );
        for j in 1..=n {
            views.push(View {
                at: start + (end - start) * u64::from(j) / u64::from(n),
                angle: wrap(a + delta * j as i32 / n as i32),
            });
        }
    }
    ensure!(
        views.len() <= 61,
        "reduce turns to at most 60 angular steps"
    );
    Ok(views)
}
fn boundary(views: &[View], i: usize, duration: u64) -> u64 {
    if i == 0 {
        0
    } else if i == views.len() {
        duration
    } else {
        (views[i - 1].at + views[i].at) / 2
    }
}
// Use a separate parent for joint translation, preserving every rotation
// and all of the original inverse kinematics keys in the child.
fn offset(p: &mut Layer, views: &[View], f: impl Fn(View) -> f64) -> Layer {
    let id = format!("{}Yaw", p.id.as_deref().unwrap());
    let mut parent = group();
    parent.id = Some(id.clone());
    parent.parent = p.parent.replace(id);
    parent.center = Some([f(views[0]), 0.]);
    for &v in views.iter().skip(1) {
        parent.keys.push(Key {
            at: seconds(v.at),
            center: Some([f(v), 0.]),
            ease: Some("linear".into()),
            ..Default::default()
        });
    }
    parent
}
fn visibility(p: &mut Layer, views: &[View], show: impl Fn(View) -> bool) {
    let mut state = show(views[0]);
    p.opacity = Some(f64::from(state));
    for (i, &v) in views.iter().enumerate().skip(1) {
        if state != show(v) {
            let t = boundary(views, i, 0);
            if t > 1 {
                p.keys.push(Key {
                    at: seconds(t - 1),
                    opacity: Some(f64::from(state)),
                    ..Default::default()
                });
            }
            state = !state;
            p.keys.push(Key {
                at: seconds(t),
                opacity: Some(f64::from(state)),
                ..Default::default()
            });
        }
    }
}
fn faces(p: &Layer, views: &[View], out: &mut Vec<Layer>) {
    for (side, id) in [(0, "face"), (-1, "faceLeft"), (1, "faceRight")] {
        if !views.iter().any(|v| v.profile() == side) && side != 0 {
            continue;
        }
        let mut face = p.clone();
        face.id = Some(id.into());
        face.profile = side;
        face.features.get_or_insert_with(Default::default);
        let transform = |v: View| {
            let x = if side == 0 {
                v.side() * 29.
            } else {
                f64::from(side) * 45.
            };
            let scale = if side == 0 {
                0.62 - v.side().abs() * 0.15
            } else {
                0.52
            };
            ([x, -64.], scale)
        };
        let (center, scale) = transform(views[0]);
        face.center = Some(center);
        face.scale = Some(scale);
        let mut gate = group();
        gate.id = Some(format!("{id}Gate"));
        gate.parent = face.parent.replace(gate.id.clone().unwrap());
        visibility(&mut gate, views, |v| {
            v.profile() == side && v.angle.abs() <= 105
        });
        for &v in views.iter().skip(1) {
            let (center, scale) = transform(v);
            face.keys.push(Key {
                at: seconds(v.at),
                center: Some(center),
                scale: Some(scale),
                ease: Some("linear".into()),
                ..Default::default()
            });
        }
        out.extend([gate, face]);
    }
}
fn drawings(
    mut p: Layer,
    views: &[View],
    duration: u64,
    out: &mut Vec<Layer>,
    mut draw: impl FnMut(i32) -> String,
) {
    let id = p.id.clone().unwrap();
    let mut img = Layer {
        kind: "image".into(),
        size: p.size.take(),
        pivot: p.pivot.take(),
        parent: Some(id.clone()),
        ..Default::default()
    };
    p.kind = "group".into();
    p.asset = None;
    out.push(p);
    for (i, v) in views.iter().enumerate() {
        let asset = draw(v.angle);
        let end = seconds(boundary(views, i + 1, duration));
        if img.asset.as_ref() == Some(&asset) {
            out.last_mut().unwrap().end = Some(end);
            continue;
        }
        img.id = Some(format!("{id}View{i}"));
        img.asset = Some(asset);
        img.start = Some(seconds(boundary(views, i, duration)));
        img.end = Some(end);
        out.push(img.clone());
    }
}
fn svg(art: &mut Artwork, size: &str, body: String) -> String {
    save(
        format!("<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 {size}'>{body}</svg>"),
        art,
    )
}
pub(in crate::story::rig) fn dress(
    s: &Style,
    actor: &Layer,
    parts: &mut Vec<Layer>,
    duration: u64,
    art: &mut Artwork,
) -> Result<()> {
    let views = track(actor, duration)?;
    let mut stock = Artwork::new();
    super::dress(s, actor, parts, duration, &mut stock, &views);
    let mut out = vec![];
    for mut p in parts.drain(..) {
        let id = p.id.clone().unwrap();
        let left = id.starts_with("left");
        let sign = if left { -1. } else { 1. };
        // Repeat the nearer sleeve above the torso using the same joint,
        // so hand and elbow poses stay synchronized when depth swaps.
        if id.ends_with("Arm") || id.ends_with("Forearm") || id.contains("Hand") {
            let near = |v: View| sign * v.side() < -0.47;
            if views.iter().copied().any(near) {
                let mut overlay = Layer {
                    kind: "image".into(),
                    id: Some(format!("{id}Near")),
                    parent: Some(id.clone()),
                    pivot: p.pivot,
                    size: p.size,
                    asset: p.asset.clone(),
                    depth: 1,
                    ..Default::default()
                };
                if p.start.is_none() && p.end.is_none() {
                    visibility(&mut overlay, &views, near);
                    out.push(overlay);
                }
            }
        }
        match id.as_str() {
            "head" => drawings(p, &views, duration, &mut out, |a| {
                svg(art, "160 160", art::turned_head(s, a))
            }),
            "body" => drawings(p, &views, duration, &mut out, |a| {
                svg(art, "130 126", art::turned_body(s, a))
            }),
            "face" => faces(&p, &views, &mut out),
            "leftFoot" | "rightFoot" => drawings(p, &views, duration, &mut out, |a| {
                let flip = if (30..=150).contains(&a.abs()) {
                    a < 0
                } else {
                    left
                };
                svg(art, "72 44", art::shoe(s, flip))
            }),
            "leftArm" | "rightArm" | "leftLeg" | "rightLeg" => {
                let arm = id.ends_with("Arm");
                let index = usize::from(!left);
                if !arm
                    || (actor.drive.arms[index].is_empty() && actor.drive.grabs[index].is_empty())
                {
                    if arm
                        && actor.stride_frames.is_empty()
                        && actor.pose.is_none()
                        && actor.beats.is_empty()
                        && matches!(
                            actor.action.as_deref(),
                            None | Some("idle" | "walk" | "nod")
                        )
                    {
                        // Relax the outward shoulder angle as the actor turns sideways.
                        let mut shoulder =
                            offset(&mut p, &views, |v| -sign * v.side().powi(2) * 52.);
                        shoulder.rotation = Some(sign * 20. * views[0].side().powi(2));
                        for (k, v) in shoulder.keys.iter_mut().zip(&views[1..]) {
                            k.rotation = Some(sign * 20. * v.side().powi(2));
                        }
                        // Rotate about the shoulder, not the actor's origin.
                        let base = p.center.take().unwrap();
                        for [x, y] in std::iter::once(&mut shoulder.center)
                            .chain(shoulder.keys.iter_mut().map(|k| &mut k.center))
                            .flatten()
                        {
                            *x += base[0];
                            *y += base[1];
                        }
                        p.center = Some([0., 0.]);
                        out.push(shoulder);
                    } else {
                        out.push(offset(&mut p, &views, |v| {
                            -sign * v.side().powi(2) * if arm { 52. } else { 26. }
                        }));
                    }
                }
                out.push(p);
            }
            "hat" if matches!(s.hat, Some(Hat::Cap)) => {
                drawings(p, &views, duration, &mut out, |a| {
                    let c = s.hat_color.as_ref().unwrap_or(&s.shirt);
                    let shape = art::hat(Hat::Cap, c);
                    let body = if a.abs() >= 120 {
                        format!(
                            "<path fill='{c}' d='M20 70Q20 10 87 9Q154 10 154 70Z'/><path fill='#201D39' d='M65 70Q87 28 109 70Z'/><rect x='63' y='64' width='48' height='8' rx='3' fill='{c}'/>"
                        )
                    } else if a < 0 {
                        format!("<g transform='translate(174 0) scale(-1 1)'>{shape}</g>")
                    } else {
                        shape
                    };
                    svg(art, "174 88", body)
                })
            }
            "glasses" => {
                for (side, parent) in [(-1, "faceLeft"), (1, "faceRight")] {
                    if !views.iter().any(|v| v.profile() == side) {
                        continue;
                    }
                    let mut lens = p.clone();
                    lens.parent = Some(parent.into());
                    lens.id = Some(format!("glasses{parent}"));
                    let x = if side == 1 { 42 } else { 118 };
                    let c = s.glasses.as_ref().unwrap();
                    paint(
                        &mut lens,
                        "160 64",
                        format!(
                            "<circle cx='{x}' cy='32' r='29' stroke='{c}' stroke-width='5' fill='none'/>"
                        ),
                        art,
                    );
                    out.push(lens);
                }
                out.push(p);
            }
            "badge" => {
                visibility(&mut p, &views, |v| v.angle.abs() < 75);
                out.push(p);
            }
            "scarf" => {
                let mut gate = group();
                gate.id = Some("scarfGate".into());
                gate.parent = p.parent.replace("scarfGate".into());
                visibility(&mut gate, &views, |v| v.angle.abs() < 120);
                out.push(gate);
                out.push(offset(&mut p, &views, |v| 27. - v.side() * 26.));
                out.push(p);
            }
            "pony" | "cape" => {
                let gate = offset(&mut p, &views, |v| match id.as_str() {
                    "pony" => 51. * (1. - v.side()),
                    _ => 14. - v.side() * 38.,
                });

                out.push(gate);
                out.push(p);
            }
            _ => out.push(p),
        }
    }
    for p in &out {
        if let Some(id) = &p.asset
            && let Some(svg) = stock.remove(id)
        {
            art.insert(id.clone(), svg);
        }
    }
    *parts = out;
    Ok(())
}
