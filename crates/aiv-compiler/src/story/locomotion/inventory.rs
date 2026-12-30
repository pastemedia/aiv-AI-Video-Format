//! Bind stock objects after all carried poses have been resolved. The arm
//! adjustment is local to this shot and cannot leak into a later empty hand.
use super::*;

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(in crate::story) enum Exchange {
    Take,
    Put,
}

pub(in crate::story) fn prepare(story: &mut Story) -> Result<()> {
    for scene in &mut story.scenes {
        let mut occupied = std::collections::BTreeSet::new();
        for i in 0..scene.layers.len() {
            let item = &scene.layers[i];
            let Some(id) = item.held_by.clone() else {
                ensure!(item.exchange.is_none(), "exchange requires heldBy");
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
                let table = object
                    .center
                    .context("exchange requires a tabletop center")?;
                let rest = actor.stride_frames[0];
                actor.stride_frames.clear();
                let duration = ms(scene.duration)?;
                ensure!(duration >= 240, "exchange needs at least 0.24s");
                for n in 0..=16 {
                    let at = (duration * n / 16) as f64 / 1000.;
                    let u = n as f64 / 16.;
                    let t = match exchange {
                        Exchange::Put => u,
                        Exchange::Take => 1. - u,
                    };
                    let progress = smooth(t / 0.8);
                    let mut center =
                        blend([x + grip[0] * scale, y + grip[1] * scale], table, progress);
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
                    frame.arms[side] = blend(hand, rest.arms[side], smooth((t - 0.48) / 0.52));
                    actor.stride_frames.push(frame);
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
            } else {
                if actor.stride_frames[0].at != 0. {
                    actor.stride_frames.insert(0, Frame::default());
                }
                for frame in &mut actor.stride_frames {
                    frame.arms[side] = angles;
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
