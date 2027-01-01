//! Solve a synchronized set of straight or arcing paths before emitting keys.
use super::*;

#[derive(Clone, Copy, Default)]
pub(super) struct Lane {
    pub rise: f64,
    pub run: bool,
    pub pass: bool,
}

pub(super) const STEPS: u64 = 8;

pub(super) fn arc(k: u64) -> f64 {
    // Flat near the middle to give crossing actors time to pass.
    [0., 0.42, 0.76, 0.95, 1., 0.95, 0.76, 0.42, 0.][k as usize]
}

struct Route {
    from: f64,
    to: f64,
    radius: f64,
    options: Vec<f64>,
}

// Test the entire swept segment, including collisions between sampled keys.
// Inside the horizontal exclusion interval, lane separation is smallest
// at one of its ends because the sampled arc is concave.
fn clear(a: &Route, b: &Route, rise: f64, span: u64) -> bool {
    let x = a.from - b.from;
    let dx = a.to - b.to - x;
    let w = a.radius + b.radius - 0.001;
    if dx.abs() < 1e-8 {
        return x.abs() >= w;
    }
    let p = (-w - x) / dx;
    let q = (w - x) / dx;
    let lo = p.min(q).max(0.);
    let hi = p.max(q).min(1.);
    if lo >= hi {
        return true;
    }
    let height = |u: f64| {
        let t = u * span as f64;
        let k = (1..STEPS)
            .find(|k| (span * k / STEPS) as f64 >= t)
            .unwrap_or(STEPS);
        let left = (span * (k - 1) / STEPS) as f64;
        let right = (span * k / STEPS) as f64;
        arc(k - 1) + (arc(k) - arc(k - 1)) * (t - left) / (right - left)
    };
    rise.abs() * height(lo).min(height(hi)) >= w * 0.23
}

fn assign(routes: &[Route], obstacles: &[Route], lanes: &mut [Lane], i: usize, span: u64) -> bool {
    if i == routes.len() {
        return true;
    }
    let r = &routes[i];
    for &rise in &r.options {
        if obstacles.iter().all(|o| clear(r, o, rise, span))
            && (0..i).all(|j| clear(r, &routes[j], rise - lanes[j].rise, span))
        {
            lanes[i].rise = rise;
            if assign(routes, obstacles, lanes, i + 1, span) {
                return true;
            }
        }
    }
    false
}

pub(super) fn plan(
    scene: &Scene,
    order: &[usize],
    batch: &[Move],
    from: &[f64],
    width: f64,
    span: u64,
) -> Result<(Vec<f64>, Vec<Lane>)> {
    let lookup = |name: &str| {
        order
            .iter()
            .position(|&i| scene.layers[i].character.as_deref() == Some(name))
            .with_context(|| format!("unknown performer {name}"))
    };
    let mut lanes = vec![Lane::default(); order.len()];
    let mut destinations = vec![None; order.len()];
    let mut following = vec![None; order.len()];
    let mut curved = vec![false; order.len()];
    for m in batch {
        ensure!(
            m.routed() && ms(m.duration)? == span,
            "use matching durations for simultaneous routes"
        );
        let i = lookup(m.actor.as_deref().context("missing actor")?)?;
        ensure!(
            destinations[i].is_none() && following[i].is_none(),
            "give each actor one route at a time"
        );
        match m.kind.as_str() {
            "stops" => {
                ensure!(m.value == "here", "stop at the current position");
                destinations[i] = Some(from[i]);
            }
            "follows" => following[i] = Some(lookup(&m.value)?),
            _ => {
                let x = width * f64::from(percent(&m.value)?) / 100.;
                ensure!((x - from[i]).abs() > 0.001, "actor is already there");
                destinations[i] = Some(x);
                curved[i] = m.kind == "curves";
                lanes[i].run = m.kind == "runs";
            }
        }
    }
    // Following copies displacement, including through chains. Resolving
    // by passes makes direction order irrelevant and bounds cycle detection.
    for _ in order {
        for (i, &target) in following.iter().enumerate() {
            if let Some(j) = target
                && let Some(x) = destinations[j]
            {
                let delta = x - from[j];
                ensure!(
                    delta.abs() > 0.001 && (from[j] - from[i]) * delta > 0.,
                    "follow a moving leader ahead of you"
                );
                destinations[i] = Some(from[i] + delta);
                lanes[i].run = lanes[j].run;
            }
        }
    }
    let mut routes = Vec::new();
    for (i, &index) in order.iter().enumerate() {
        let to = if following[i].is_some() {
            destinations[i]
                .context("follow a moving leader in the same time slot, without cycles")?
        } else {
            destinations[i].unwrap_or(from[i])
        };
        ensure!((0.0..=width).contains(&to), "keep followers on stage");
        let scale = scene.layers[index].scale.unwrap_or(1.);
        scalar(2, scale)?;
        let mut options = vec![];
        if !curved[i] {
            options.push(0.);
        }
        if (to - from[i]).abs() > 0.001 {
            options.extend([-105. * scale, 80. * scale, -175. * scale]);
        }
        routes.push(Route {
            from: from[i],
            to,
            radius: 110. * scale,
            options,
        });
    }
    let mut obstacles = vec![];
    for l in &scene.layers {
        if l.kind == "image"
            && l.id.as_deref().is_some_and(|id| id.starts_with("object_"))
            && l.parent.is_none()
            && !l.fixed
            && l.keys.is_empty()
        {
            let x = l.center.context("place the floor prop")?[0];
            obstacles.push(Route {
                from: x,
                to: x,
                radius: l.size.context("size the floor prop")?[0] * l.scale.unwrap_or(1.) / 2.,
                options: vec![],
            });
        }
    }
    ensure!(
        assign(&routes, &obstacles, &mut lanes, 0, span),
        "blocked route: leave room at each end or split the movement"
    );
    Ok((routes.iter().map(|r| r.to).collect(), lanes))
}
