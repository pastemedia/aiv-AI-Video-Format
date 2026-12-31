//! Bind inventory objects after all carried poses have been resolved. The arm
//! adjustment is local to this shot and cannot leak into a later empty hand.
use super::*;

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(in crate::story) enum Exchange {
    Eat,
    Drink,
    Unlock,
    Take,
    Put,
}

pub(in crate::story) fn prepare(story: &mut Story) -> Result<()> {
    for scene in &mut story.scenes {
        let mut occupied = std::collections::BTreeSet::new();
        for i in 0..scene.layers.len() {
            let item = &scene.layers[i];
            let Some(id) = item.held_by.clone() else {
                ensure!(
                    item.exchange.is_none() && item.pass_to.is_none(),
                    "exchange and passTo require heldBy"
                );
                continue;
            };
            ensure!(occupied.insert(id.clone()), "one object per visitor");
            ensure!(
                item.kind == "image"
                    && item.parent.is_none()
                    && item.keys.is_empty()
                    && !item.fixed,
                "heldBy requires an unparented static image or prop"
            );
            let j = scene
                .layers
                .iter()
                .position(|l| l.id.as_ref() == Some(&id))
                .context("unknown object holder")?;
            let mut object = item.clone();
            if let Some(to) = &item.pass_to {
                ensure!(
                    item.exchange.is_none() && occupied.insert(to.clone()),
                    "passTo needs an empty hand and no other exchange"
                );
                let k = scene
                    .layers
                    .iter()
                    .position(|l| l.id.as_ref() == Some(to))
                    .context("unknown pass recipient")?;
                let pair = scene
                    .layers
                    .get_disjoint_mut([j, k])
                    .context("pass needs two different visitors")?;
                pass(pair, &mut object, ms(scene.duration)?)?;
                scene.layers[i] = object;
                continue;
            }
            let actor = &mut scene.layers[j];
            ensure!(
                actor.kind == "character" && !actor.stride_frames.is_empty(),
                "heldBy requires a routed human visitor"
            );
            let dir = match actor.facing {
                Some(Facing::Right) => 1.,
                Some(Facing::Left) => -1.,
                _ => bail!("object carrier needs a side view"),
            };
            let side = usize::from(dir < 0.);
            let scale = actor.scale.unwrap_or(1.);
            let [x, y] = actor.center.context("missing visitor center")?;
            let grip = [dir * 79., 20.];
            let angles = motion::solve([grip[0] + dir * 10., grip[1] + 26.], dir);
            if let Some(exchange) = object.exchange {
                ensure!(
                    actor.keys.is_empty() && actor.stride_frames.len() == 1,
                    "exchange requires a stationary visitor"
                );
                let target = match exchange {
                    Exchange::Eat | Exchange::Drink => [x + dir * 72. * scale, y - 74. * scale],
                    Exchange::Unlock => [x + dir * 126. * scale, y - 4. * scale],
                    _ => object
                        .center
                        .context("exchange requires a tabletop center")?,
                };
                let rest = actor.stride_frames[0];
                actor.stride_frames.clear();
                let duration = ms(scene.duration)?;
                ensure!(duration >= 240, "exchange needs at least 0.24s");
                for n in 0..=16 {
                    let at = (duration * n / 16) as f64 / 1000.;
                    let u = n as f64 / 16.;
                    let t = match exchange {
                        Exchange::Eat | Exchange::Drink | Exchange::Unlock => 2. * u.min(1. - u),
                        Exchange::Put => u,
                        Exchange::Take => 1. - u,
                    };
                    let progress = smooth(t / 0.8);
                    let mut center =
                        blend([x + grip[0] * scale, y + grip[1] * scale], target, progress);
                    center[1] -= scale * 22. * 4. * progress * (1. - progress);
                    let mut frame = rest;
                    frame.at = at;
                    let hand = motion::solve(
                        [
                            (center[0] - x) / scale + dir * 10.,
                            (center[1] - y) / scale + 26.,
                        ],
                        dir,
                    );
                    let release = match exchange {
                        Exchange::Drink | Exchange::Unlock => 0.,
                        Exchange::Eat => smooth((u - 0.5) * 2.),
                        _ => smooth((t - 0.48) / 0.52),
                    };
                    frame.arms[side] = blend(hand, rest.arms[side], release);
                    actor.stride_frames.push(frame);
                    if n == 0 {
                        object.center = Some(center);
                    } else {
                        object.keys.push(Key {
                            at,
                            opacity: matches!(exchange, Exchange::Eat)
                                .then_some(1. - smooth((u - 0.4) / 0.12)),
                            rotation: matches!(exchange, Exchange::Drink)
                                .then_some(-dir * 36. * progress),
                            center: Some(center),
                            ease: Some("linear".into()),
                            ..Default::default()
                        });
                    }
                }
            } else {
                if actor.stride_frames[0].at != 0. {
                    actor.stride_frames.insert(0, Frame::default());
                }
                // A visitor can stand up and turn away after receiving an item.
                // Shift the object between the two profile grips during the turn.
                let mut start = 0.;
                let mut direction = dir;
                for turn in &actor.turns {
                    let next = match turn.facing {
                        Facing::Right => 1.,
                        Facing::Left => -1.,
                        _ => bail!("held object needs profile turns"),
                    };
                    object.keys.push(Key {
                        at: turn.at,
                        center: Some([next * 79., 20.]),
                        ease: Some("linear".into()),
                        ..Default::default()
                    });
                    for frame in &mut actor.stride_frames {
                        if frame.at < start || frame.at >= turn.at {
                            continue;
                        }
                        let u = (frame.at - start) / (turn.at - start);
                        let x = lerp(direction, next, u) * 79.;
                        for (arm, sign) in [1., -1.].into_iter().enumerate() {
                            let weight = if direction == next {
                                f64::from(sign == direction)
                            } else if sign == direction {
                                1. - smooth((u - 0.5) * 2.)
                            } else {
                                smooth(u * 2.)
                            };
                            frame.arms[arm] = blend(
                                frame.arms[arm],
                                motion::solve([x + sign * 10., 46.], sign),
                                weight,
                            );
                        }
                    }
                    start = turn.at;
                    direction = next;
                }
                for frame in &mut actor.stride_frames {
                    if frame.at >= start {
                        frame.arms[usize::from(direction < 0.)] = if direction == dir {
                            angles
                        } else {
                            angles.map(|a| -a)
                        };
                    }
                }
                object.parent = Some(id);
                object.center = Some(grip);
                object.size = object.size.map(|v| v.map(|n| n / scale));
            }
            scene.layers[i] = object;
        }
    }
    Ok(())
}

// Maintain a single world-space image through the overlap between grips.
// Each wrist aims for its own edge of the object during the shared hold.
fn pass(mut pair: [&mut Layer; 2], object: &mut Layer, duration: u64) -> Result<()> {
    ensure!(duration >= 600, "allow at least 0.6s for a pass");
    let mut origins = [[0.; 2]; 2];
    let mut scales = [1.; 2];
    let mut rest = [Frame::default(); 2];
    let mut grips = [[0.; 2]; 2];
    for (i, actor) in pair.iter().enumerate() {
        ensure!(
            actor.kind == "character"
                && actor.keys.is_empty()
                && actor.stride_frames.len() == 1
                && actor.stride_frames[0].at == 0.,
            "pass requires stationary routed visitors"
        );
        origins[i] = actor.center.context("missing visitor center")?;
        scales[i] = actor.scale.unwrap_or(1.);
        rest[i] = actor.stride_frames[0];
    }
    let dir = (origins[1][0] - origins[0][0]).signum();
    let unit = scales[0].min(scales[1]);
    let distance = (origins[1][0] - origins[0][0]).abs();
    ensure!(
        distance >= 145. * unit
            && distance <= 290. * unit
            && (origins[1][1] - origins[0][1]).abs() <= 55. * unit,
        "pass needs nearby visitors at the same height, try chairs at 41% and 59%"
    );
    for (i, actor) in pair.iter_mut().enumerate() {
        let sign = if i == 0 { dir } else { -dir };
        ensure!(
            actor.facing
                == Some(if sign > 0. {
                    Facing::Right
                } else {
                    Facing::Left
                }),
            "visitors must face each other to pass"
        );
        grips[i] = [
            origins[i][0] + sign * 79. * scales[i],
            origins[i][1] + 20. * scales[i],
        ];
        actor.stride_frames.clear();
    }
    for n in 0..=24 {
        let at = (duration * n / 24) as f64 / 1000.;
        let t = n as f64 / 24.;
        let a = smooth((t - 0.06) / 0.38);
        let b = smooth((t - 0.56) / 0.38);
        let contact = a - b;
        let mut center = blend(grips[0], grips[1], (a + b) * 0.5);
        center[1] -= 23. * unit * contact;
        for (i, actor) in pair.iter_mut().enumerate() {
            let sign = if i == 0 { dir } else { -dir };
            let arm = usize::from(sign < 0.);
            let weight = if i == 0 {
                1. - smooth((t - 0.53) / 0.36)
            } else {
                smooth((t - 0.11) / 0.36)
            };
            let target = motion::solve(
                [
                    (center[0] - origins[i][0]) / scales[i] + sign * (10. - 23. * contact),
                    (center[1] - origins[i][1]) / scales[i] + 26.,
                ],
                sign,
            );
            let mut frame = rest[i];
            frame.at = at;
            frame.arms[arm] = blend(frame.arms[arm], target, weight);
            actor.stride_frames.push(frame);
        }
        if n == 0 {
            object.center = Some(center);
        } else {
            object.keys.push(Key {
                at,
                center: Some(center),
                ease: Some("linear".into()),
                ..Default::default()
            });
        }
    }
    Ok(())
}
