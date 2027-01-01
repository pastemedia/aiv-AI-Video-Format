//! Move performers and their floor shadows together on the dialogue clock.
use super::*;
mod routes;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Move {
    pub kind: String,
    pub at: f64,
    pub duration: f64,
    value: String,
    actor: Option<String>,
}

pub(super) fn percent(value: &str) -> Result<u8> {
    let n = value
        .strip_suffix('%')
        .context("use a percentage like 70%")?
        .parse::<u8>()?;
    ensure!(
        (5..=95).contains(&n) && value == format!("{n}%"),
        "use 5% to 95%"
    );
    Ok(n)
}

impl Move {
    pub(super) fn routed(&self) -> bool {
        matches!(
            self.kind.as_str(),
            "moves" | "runs" | "curves" | "follows" | "stops"
        )
    }
    pub(super) fn individual(&self) -> bool {
        self.routed()
            || matches!(
                self.kind.as_str(),
                "moves" | "approaches" | "crosses" | "departs"
            )
    }
}

pub(super) fn opening(scene: &Scene) -> Result<u64> {
    if scene.blocking.is_empty() {
        return Ok(0);
    }
    ensure!(
        !scene.performances.is_empty() && scene.blocking.len() <= 12,
        "use up to 12 movements with acting directions"
    );
    let first = &scene.blocking[0];
    if first.kind == "enter" {
        ms(first.duration)
    } else {
        Ok(0)
    }
}

pub(super) fn stage(scene: &mut Scene, order: &[usize], size: [u32; 2]) -> Result<()> {
    if scene.blocking.is_empty() {
        return Ok(());
    }
    let width = f64::from(size[0]);
    let duration = ms(scene.duration)?;
    let last = scene.performances.last().context("missing acting cue")?;
    let finish = ms(last.at.context("missing turn time")?)? + last.response + 750;
    let base: Vec<_> = order
        .iter()
        .map(|&i| scene.layers[i].center.unwrap()[0] - width / 2.)
        .collect();
    ensure!(
        base.windows(2).all(|w| w[0] < w[1]),
        "stage actors in left-to-right order"
    );
    let side = |v: &str| match v {
        "left" => Ok(-1.),
        "right" => Ok(1.),
        _ => bail!("use left or right"),
    };
    let mut offset = match scene.blocking.iter().find(|m| m.kind == "walk") {
        Some(m) => -side(&m.value)? * width * 0.16,
        None => 0.,
    };
    let mut spacing = 1.;
    let mut previous = 0;
    let mut paths = vec![vec![]; order.len()];
    let mut initial: Vec<_> = base.iter().map(|x| width / 2. + offset + x).collect();
    let mut positions = initial.clone();
    let slot_of = |id: &str| {
        order
            .iter()
            .position(|&i| scene.layers[i].character.as_deref() == Some(id))
    };
    for &idx in order {
        scalar(2, scene.layers[idx].scale.unwrap_or(1.))?;
    }
    let scale = |i: usize| scene.layers[order[i]].scale.unwrap_or(1.);
    let gap = |i, j| 110. * (scale(i) + scale(j));
    let mut individual = false;
    let mut next = 0;
    for (n, m) in scene.blocking.iter().enumerate() {
        if n < next {
            continue;
        }
        let start = ms(m.at)?;
        let end = start + ms(m.duration)?;
        ensure!(
            start >= previous && end >= start + 400 && end <= duration,
            "order movements, allow 0.4s each and keep them inside the scene"
        );
        previous = end;
        let mut from = positions.clone();
        let mut lanes = vec![routes::Lane::default(); order.len()];
        match m.kind.as_str() {
            "walk" | "formation" => {
                ensure!(
                    !individual,
                    "put group walks and formations before individual movements"
                );
                ensure!(m.actor.is_none(), "walk and formation move the whole cast");
                if m.kind == "walk" {
                    let new = side(&m.value)? * width * 0.16;
                    ensure!(new != offset, "alternate walking directions");
                    offset = new;
                } else {
                    let new = match m.value.as_str() {
                        "close" => 0.8,
                        "wide" => 1.,
                        _ => bail!("use Formation close or wide"),
                    };
                    ensure!(new != spacing, "formation is already {}", m.value);
                    spacing = new;
                }
                for (x, base) in positions.iter_mut().zip(&base) {
                    *x = width / 2. + offset + spacing * base;
                }
            }
            _ if m.routed() => {
                individual = true;
                next = n + 1;
                while next < scene.blocking.len() && ms(scene.blocking[next].at)? == start {
                    next += 1;
                }
                (positions, lanes) = routes::plan(
                    scene,
                    order,
                    &scene.blocking[n..next],
                    &from,
                    width,
                    end - start,
                )?;
            }
            "approaches" | "crosses" => {
                individual = true;
                let i = slot_of(m.actor.as_deref().context("missing mover")?)
                    .context("unknown mover")?;
                let target = slot_of(&m.value);
                ensure!(target != Some(i), "choose a different target");
                if m.kind == "crosses" {
                    let j = target.context("cross with another performer")?;
                    positions.swap(i, j);
                    lanes[if order[i] < order[j] { i } else { j }].pass = true;
                } else {
                    let id = format!("object_{}", m.value);
                    let prop = scene.layers.iter().find(|l| l.id.as_ref() == Some(&id));
                    let (x, stop) = match (target, prop) {
                        (Some(j), None) => (from[j], gap(i, j)),
                        (None, Some(l)) => {
                            ensure!(
                                l.kind == "image"
                                    && l.keys.is_empty()
                                    && l.parent.is_none()
                                    && !l.fixed
                                    && l.start.is_none()
                                    && l.end.is_none(),
                                "approach a stationary floor prop"
                            );
                            let pscale = l.scale.unwrap_or(1.);
                            scalar(2, pscale)?;
                            let [pw, ph] = l.size.context("missing prop size")?;
                            ensure!(pw > 0. && ph > 0., "prop size must be positive");
                            (
                                l.center.context("place the prop first")?[0],
                                110. * scale(i) + pw * pscale / 2.,
                            )
                        }
                        _ => bail!("unknown or ambiguous destination {}", m.value),
                    };
                    ensure!((x - from[i]).abs() > stop + 1., "already near {}", m.value);
                    positions[i] = x - (x - from[i]).signum() * stop;
                }
                ensure!(
                    (positions[i] - from[i]).abs() > 0.001,
                    "actor is already there"
                );
                let moved: &[usize] = match target {
                    Some(j) if m.kind == "crosses" => &[i, j],
                    _ => &[i],
                };
                for &mover in moved {
                    for j in 0..order.len() {
                        if j == mover {
                            continue;
                        }
                        ensure!(
                            (positions[mover] - positions[j]).abs() + 0.001 >= gap(mover, j),
                            "leave more room between performers"
                        );
                        if m.kind != "crosses" || !moved.contains(&j) {
                            ensure!(
                                (from[mover] - from[j]) * (positions[mover] - positions[j]) > 0.,
                                "cross the adjacent performer first"
                            );
                        }
                    }
                }
            }
            "enter" | "exit" | "departs" => {
                let sign = side(&m.value)?;
                let slot = (0..order.len())
                    .max_by(|&i, &j| (positions[i] * sign).total_cmp(&(positions[j] * sign)))
                    .unwrap();
                let actor = &scene.layers[order[slot]];
                ensure!(
                    m.actor.is_some() && actor.character == m.actor,
                    "use the outermost actor on that side"
                );
                let outside = width * (0.5 + sign * 0.5) + sign * 230. * actor.scale.unwrap_or(1.);
                if m.kind == "enter" {
                    ensure!(
                        n == 0 && start == 0,
                        "enter must be the first movement at zero"
                    );
                    initial[slot] = outside;
                    from[slot] = outside;
                } else {
                    ensure!(
                        n + 1 == scene.blocking.len() && start >= finish,
                        "exit after the last reaction and other movements"
                    );
                    positions[slot] = outside;
                }
            }
            _ => bail!("unknown movement {}", m.kind),
        }
        for (slot, path) in paths.iter_mut().enumerate() {
            let x = positions[slot];
            if (from[slot] - x).abs() > 0.001 {
                path.push((start, end, x, lanes[slot]));
            }
        }
    }
    for (slot, (&index, path)) in order.iter().zip(paths).enumerate() {
        let actor = &mut scene.layers[index];
        let scale = actor.scale.unwrap_or(1.);
        scalar(2, scale)?;
        let mut point = actor.center.unwrap();
        point[0] = initial[slot];
        actor.center = Some(point);
        let mut keys = Vec::new();
        let mut last = 0;
        let mut count = 0;
        let key = |t: u64, p| Key {
            at: t as f64 / 1000.,
            center: Some(p),
            ease: Some("linear".into()),
            ..Default::default()
        };
        for (a, b, x, lane) in path {
            if a > last {
                keys.push(key(a, point));
            }
            let stride = if lane.run { 132. } else { 96. };
            let cycles = (((point[0] - x).abs() / (stride * scale)).round() as usize).max(1);
            ensure!(
                cycles as u64 * (if lane.run { 160 } else { 240 }) <= b - a,
                "allow more time for {} to walk",
                actor.character.as_ref().unwrap()
            );
            count += cycles * 8 + usize::from(a > last);
            ensure!(count <= 128, "split long walks into shorter scenes");
            actor.drive.walks.push((a, b, cycles));
            // The back layer takes the far lane. Keep horizontal velocity
            // constant for the foot solver and return to the baseline.
            if lane.run {
                actor.drive.runs.push(a);
            }
            if lane.rise != 0. {
                for k in 1..routes::STEPS {
                    let t = a + (b - a) * k / routes::STEPS;
                    let u = (t - a) as f64 / (b - a) as f64;
                    keys.push(key(
                        t,
                        [
                            point[0] + (x - point[0]) * u,
                            point[1] + lane.rise * routes::arc(k),
                        ],
                    ));
                }
            } else if lane.pass {
                for quarter in [1, 3] {
                    let t = a + (b - a) * quarter / 4;
                    let u = (t - a) as f64 / (b - a) as f64;
                    keys.push(key(
                        t,
                        [point[0] + (x - point[0]) * u, point[1] - 92. * scale],
                    ));
                }
            }
            point[0] = x;
            keys.push(key(b, point));
            last = b;
        }
        actor.keys = keys.clone();
        let shadow_id = format!("{}Shadow", actor.id.as_ref().unwrap());
        if let Some(shadow) = scene
            .layers
            .iter_mut()
            .find(|l| l.id.as_ref() == Some(&shadow_id))
        {
            ensure!(
                shadow.kind == "ellipse" && shadow.keys.is_empty(),
                "expected stationary ellipse for {shadow_id}"
            );
            let p = shadow.center.as_mut().context("missing shadow center")?;
            p[0] = initial[slot];
            for k in &mut keys {
                k.center.as_mut().unwrap()[1] += p[1] - point[1];
            }
            shadow.keys = keys;
        }
    }
    Ok(())
}
