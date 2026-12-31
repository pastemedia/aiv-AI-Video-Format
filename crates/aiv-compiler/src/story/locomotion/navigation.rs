//! Resolve static stage geometry once at compile time. All distances are
//! measured at the soles until the route is lowered to chest coordinates.
use super::*;
use props::Kind::{Bench, Chair, Door};
use std::collections::BTreeMap;

#[derive(Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(in crate::story) enum Surface {
    Ground,
    Obstacle,
    Stairs,
    Decor,
}
use Surface::*;

struct Shape {
    index: usize,
    center: Point,
    width: f64,
    top: f64,
    bottom: f64,
    role: Option<Surface>,
}
fn shape(index: usize, l: &Layer) -> Option<Shape> {
    if l.surface == Some(Decor)
        || l.parent.is_some()
        || l.fixed
        || l.body.is_some()
        || l.rotation.unwrap_or_default() != 0.
        || !l.keys.is_empty()
        || l.path.is_some()
        || l.preset.is_some()
        || l.start.is_some()
        || l.end.is_some()
        || l.delay.is_some()
        || l.z.is_some()
    {
        return None;
    }
    let center = l.center?;
    let [w, h] = match l.kind.as_str() {
        "rect" => l.size?,
        "prop" => l.size.unwrap_or(l.prop?.size(l.floors)),
        _ => return None,
    };
    let scale = l.scale.unwrap_or(1.);
    let width = w * scale;
    let top = center[1] - h * scale / 2.;
    let bottom = center[1] + h * scale / 2.;
    let n = l.count.unwrap_or(1);
    let [dx, dy] = l.step.unwrap_or_default();
    let stairs = l.kind == "rect"
        && (2..=20).contains(&n)
        && dx != 0.
        && dy != 0.
        && dx.abs() <= width + 1.
        && dy.abs() <= h * scale;
    let role = match l.surface {
        Some(Stairs) | None if stairs => Some(Stairs),
        Some(Stairs) => return None,
        _ if n != 1 => return None,
        Some(Ground) if l.kind != "rect" => return None,
        r => r,
    };
    Some(Shape {
        index,
        center,
        width,
        top,
        bottom,
        role,
    })
}

struct Route {
    moves: Vec<Move>,
    x: f64,
    floor: f64,
    scale: f64,
    dir: f64,
}
impl Route {
    fn travel(
        &mut self,
        x: f64,
        y: f64,
        action: Action,
        steps: Option<u8>,
        height: Option<f64>,
    ) -> Result<()> {
        let distance = (x - self.x) * self.dir;
        ensure!(
            distance >= 0.,
            "goTo route overlaps a step, obstacle or destination"
        );
        if distance == 0. && action == Action::Walk {
            return Ok(());
        }
        // Use at as a relative weight until all distances are known.
        let weight = match action {
            Action::Sit => 120.,
            Action::Stairs => 90. * f64::from(steps.unwrap()),
            Action::Jump => 160.,
            _ => distance / self.scale,
        };
        self.moves.push(Move {
            action,
            at: weight,
            to: (action != Action::Sit).then_some([x, y - 190. * self.scale]),
            height,
            steps,
        });
        self.x = x;
        self.floor = y;
        Ok(())
    }
    fn time(&mut self, duration: u64) -> Result<()> {
        let n = self.moves.len() as u64;
        ensure!(
            (1..=16).contains(&n) && duration >= n * 120,
            "goTo needs 1–16 moves and at least 0.12s each"
        );
        let total = self.moves.iter().map(|m| m.at).sum::<f64>();
        let mut elapsed = 0.;
        for (i, m) in self.moves.iter_mut().enumerate() {
            elapsed += m.at;
            m.at = (120. * (i + 1) as f64
                + ((duration - n * 120) as f64 * elapsed / total).round())
                / 1000.;
        }
        Ok(())
    }
}

fn plan(
    scene: &Scene,
    shapes: &[Shape],
    actor: &Layer,
    id: &str,
    doors: &mut BTreeMap<usize, u64>,
) -> Result<Layer> {
    ensure!(
        actor.kind == "character"
            && actor.moves.is_none()
            && actor.routine.is_none()
            && actor.path.is_none()
            && matches!(actor.facing, None | Some(Facing::Auto)),
        "goTo needs a character with automatic facing and no other route"
    );
    let [x, y] = actor.center.context("goTo requires center")?;
    let scale = actor.scale.unwrap_or(1.);
    scalar(2, scale)?;
    let target = shapes
        .iter()
        .find(|s| scene.layers[s.index].id.as_deref() == Some(id))
        .context("goTo needs a static named prop or rectangle")?;
    ensure!(
        scene
            .layers
            .iter()
            .filter(|l| l.id.as_deref() == Some(id))
            .count()
            == 1
            && target.role != Some(Stairs),
        "goTo requires a unique single destination"
    );
    let kind = scene.layers[target.index].prop;
    ensure!(
        !actor.exit_door || kind == Some(Door),
        "exitDoor requires a door destination"
    );
    let seat = matches!(kind, Some(Chair | Bench));
    let dir = if target.center[0] < x { -1. } else { 1. };
    let end = target.center[0]
        + dir
            * if seat {
                58. * scale
            } else {
                -target.width / 2. - 55. * scale
            };
    let feet = y + 190. * scale;
    let floor = shapes
        .iter()
        .filter(|s| {
            s.index != target.index
                && (x - s.center[0]).abs() <= s.width / 2.
                && (s.role == Some(Ground)
                    || s.role.is_none()
                        && scene.layers[s.index].kind == "rect"
                        && s.width >= 300. * scale
                        && (s.top - feet).abs() <= 100. * scale)
        })
        .min_by(|a, b| {
            (a.role != Some(Ground))
                .cmp(&(b.role != Some(Ground)))
                .then_with(|| (a.top - feet).abs().total_cmp(&(b.top - feet).abs()))
        })
        .map(|s| s.top)
        .or(scene.floor)
        .unwrap_or(if seat || kind == Some(Door) {
            target.bottom
        } else {
            feet
        });
    let mut route = Route {
        moves: vec![],
        x,
        floor,
        scale,
        dir,
    };
    let mut features: Vec<_> = shapes
        .iter()
        .filter(|s| s.index != target.index && s.role != Some(Ground))
        .collect();
    features.sort_by(|a, b| (dir * a.center[0]).total_cmp(&(dir * b.center[0])));
    for s in features {
        let l = &scene.layers[s.index];
        if s.role == Some(Stairs) {
            let [dx, dy] = l.step.unwrap();
            let n = l.count.unwrap() as u8;
            let mut a = [s.center[0] - dx, s.top - dy];
            let mut b = [
                s.center[0] + dx * f64::from(n - 1),
                s.top + dy * f64::from(n - 1),
            ];
            if dx * dir < 0. {
                std::mem::swap(&mut a, &mut b)
            }
            if (b[0] - x) * dir <= 0. || (end - a[0]) * dir <= 0. {
                continue;
            }
            ensure!(
                (a[1] - route.floor).abs() <= 2. * scale,
                "stairs must meet the current floor"
            );
            route.travel(a[0], a[1], Action::Walk, None, None)?;
            route.travel(b[0], b[1], Action::Stairs, Some(n), None)?;
        } else if (s.center[0] - x) * dir > 0.
            && (end - s.center[0]) * dir > 0.
            && (s.role == Some(Obstacle)
                || l.kind == "rect"
                    && (s.bottom - route.floor).abs() <= 2. * scale
                    && s.width < 300. * scale
                    && s.top < route.floor - 6. * scale)
        {
            let rise = route.floor - s.top;
            ensure!(
                (0. ..=145. * scale).contains(&rise) && s.width <= 180. * scale,
                "obstacle too high or wide for goTo"
            );
            let margin = dir * (s.width / 2. + 60. * scale);
            // Adjacent obstacles can leave no flat landing between jumps.
            // Replace the previous jump with one spanning both clearances.
            let mut takeoff = s.center[0] - margin;
            let mut landing = s.center[0] + margin;
            let mut height = 1.6 * rise + 35. * scale;
            if (takeoff - route.x) * dir < 0.
                && route.moves.last().is_some_and(|m| m.action == Action::Jump)
            {
                let previous = route.moves.pop().unwrap();
                let old_end = route.x;
                route.x = route.moves.last().and_then(|m| m.to).map_or(x, |p| p[0]);
                if (route.x - takeoff) * dir > 0. {
                    if let Some(walk) = route.moves.last_mut().filter(|m| m.action == Action::Walk)
                    {
                        walk.at -= (route.x - takeoff) * dir / scale;
                        ensure!(walk.at > 0., "obstacle overlaps the preceding route");
                        walk.to.as_mut().unwrap()[0] = takeoff;
                        route.x = takeoff;
                    }
                } else {
                    takeoff = route.x;
                }
                if (old_end - landing) * dir > 0. {
                    landing = old_end;
                }
                ensure!(
                    (landing - takeoff) * dir <= 300. * scale,
                    "combined obstacles too wide for goTo"
                );
                height = height.max(previous.height.unwrap());
            }
            route.travel(takeoff, route.floor, Action::Walk, None, None)?;
            route.travel(landing, route.floor, Action::Jump, None, Some(height))?;
        }
    }
    route.travel(end, route.floor, Action::Walk, None, None)?;
    let mut out = actor.clone();
    out.center = Some([x, floor - 190. * scale]);
    out.go_to = None;
    let start = ms(actor.start.unwrap_or_default())?;
    let duration = ms(actor.end.unwrap_or(scene.duration))?.saturating_sub(start);
    let mut hold = duration / 10;
    if seat {
        let h = target.bottom - target.top;
        let top = target.top + 53. * h / if kind == Some(Chair) { 110. } else { 100. };
        let drop = 130. + (top - route.floor) / scale;
        ensure!(
            (20. ..=95.).contains(&drop),
            "seat is out of reach, adjust chair height or floor"
        );
        out.seat_drop = Some(drop);
        route.travel(end, route.floor, Action::Sit, None, None)?;
    } else if kind == Some(Door) {
        ensure!(duration >= 800, "allow at least 0.8s to open a door");
        hold = 600.min(duration / 2);
        let at = start + duration - hold;
        if !scene.layers[target.index].open_door {
            doors
                .entry(target.index)
                .and_modify(|t| *t = (*t).min(at))
                .or_insert(at);
        }
    }
    if !actor.exit_door || !route.moves.is_empty() {
        route.time(duration - hold)?;
    }
    if actor.exit_door {
        route.moves.push(Move {
            action: Action::Walk,
            at: duration as f64 / 1000.,
            to: Some([target.center[0], route.floor - 190. * scale]),
            height: None,
            steps: None,
        });
    }
    out.moves = Some(route.moves);
    Ok(out)
}

pub(in crate::story) fn prepare(story: &mut Story) -> Result<()> {
    for l in story.components.iter().flat_map(|c| &c.layers) {
        ensure!(
            l.go_to.is_none()
                && l.surface.is_none()
                && l.resume_from.is_none()
                && !l.exit_door
                && !l.open_door,
            "navigation requires scene layers"
        )
    }
    // Keep only the last shot's resolved endpoints. A carried visitor keeps
    // the same standing origin and seated offset through any number of cuts.
    type Endpoint = (Option<String>, Point, f64, Option<(f64, f64)>);
    let mut endpoints: BTreeMap<String, Endpoint> = BTreeMap::new();
    for scene in &mut story.scenes {
        let previous = std::mem::take(&mut endpoints);
        for id in &scene.carry {
            if let Some(state) = previous.get(id) {
                endpoints.insert(id.clone(), state.clone());
            }
        }
        for l in &mut scene.layers {
            ensure!(
                !(l.exit_door || l.resume_from.is_some()) || l.go_to.is_some(),
                "exitDoor and resumeFrom require goTo"
            );
            if l.open_door {
                ensure!(
                    l.kind == "prop" && l.prop == Some(Door),
                    "openDoor requires a door prop"
                );
                l.door_phase = 6;
            }
            if let Some(id) = &l.resume_from {
                let (who, center, scale, seat) = previous
                    .get(id)
                    .with_context(|| format!("unknown previous destination actor {id}"))?;
                ensure!(
                    &l.character == who,
                    "resumeFrom requires the same character"
                );
                l.center = Some(*center);
                l.scale = Some(*scale);
                l.initial_seat = *seat;
            }
        }
        if !scene
            .layers
            .iter()
            .any(|l| l.go_to.is_some() || l.surface.is_some())
        {
            continue;
        }
        let mut shapes = vec![];
        for (i, l) in scene.layers.iter().enumerate() {
            if let Some(s) = shape(i, l) {
                shapes.push(s)
            } else {
                ensure!(
                    matches!(l.surface, None | Some(Decor)),
                    "invalid or moving navigation surface"
                )
            }
        }
        let mut doors = BTreeMap::new();
        for i in 0..scene.layers.len() {
            let actor = &scene.layers[i];
            if let Some(id) = &actor.go_to {
                let planned = plan(scene, &shapes, actor, id, &mut doors)
                    .with_context(|| format!("layers[{i}].goTo {id}"))?;
                if let Some(key) = &planned.id
                    && !actor.exit_door
                {
                    let start = planned.center.unwrap();
                    let end = planned
                        .moves
                        .iter()
                        .flatten()
                        .filter_map(|m| m.to)
                        .next_back()
                        .unwrap_or(start);
                    let seat = planned
                        .seat_drop
                        .map(|drop| (if end[0] < start[0] { -1. } else { 1. }, drop));
                    endpoints.insert(
                        key.clone(),
                        (
                            planned.character.clone(),
                            end,
                            planned.scale.unwrap_or(1.),
                            seat,
                        ),
                    );
                }
                scene.layers[i] = planned;
            }
        }
        if doors.is_empty() {
            continue;
        }
        // Disjoint visibility windows preserve seeking without a runtime event handler.
        for (i, mut l) in std::mem::take(&mut scene.layers).into_iter().enumerate() {
            if let Some(&at) = doors.get(&i) {
                let id = l.id.clone().unwrap();
                for phase in 0..6 {
                    l.end = Some((at + phase * 60) as f64 / 1000.);
                    scene.layers.push(l.clone());
                    l.id = Some(format!("{id}__open{}", phase + 1));
                    l.start = l.end.take();
                    l.door_phase += 1;
                }
            }
            scene.layers.push(l);
        }
    }
    Ok(())
}
