//! Move performers and their floor shadows together on the dialogue clock.
use super::*;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Move {
    pub kind: String,
    pub at: f64,
    duration: f64,
    value: String,
    actor: Option<String>,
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
    for (n, m) in scene.blocking.iter().enumerate() {
        let start = ms(m.at)?;
        let end = start + ms(m.duration)?;
        ensure!(
            start >= previous && end >= start + 400 && end <= duration,
            "order movements, allow 0.4s each and keep them inside the scene"
        );
        previous = end;
        let mut exit = None;
        match m.kind.as_str() {
            "walk" | "formation" => {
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
            }
            "enter" | "exit" => {
                let sign = side(&m.value)?;
                let slot = if sign < 0. { 0 } else { order.len() - 1 };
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
                } else {
                    ensure!(
                        n + 1 == scene.blocking.len() && start >= finish,
                        "exit after the last reaction and other movements"
                    );
                    exit = Some((slot, outside));
                }
            }
            _ => bail!("unknown movement {}", m.kind),
        }
        for (slot, path) in paths.iter_mut().enumerate() {
            let x = match exit {
                Some((i, x)) if slot == i => x,
                _ => width / 2. + offset + spacing * base[slot],
            };
            let from = path.last().map_or(initial[slot], |&(_, _, x)| x);
            if (from - x).abs() > 0.001 {
                path.push((start, end, x));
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
        for (a, b, x) in path {
            if a > last {
                keys.push(key(a, point));
            }
            let cycles = (((point[0] - x).abs() / (96. * scale)).round() as usize).max(1);
            ensure!(
                cycles as u64 * 240 <= b - a,
                "allow more time for {} to walk",
                actor.character.as_ref().unwrap()
            );
            count += cycles * 8 + usize::from(a > last);
            ensure!(count <= 128, "split long walks into shorter scenes");
            actor.drive.walks.push((a, b, cycles));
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
                k.center.as_mut().unwrap()[1] = p[1];
            }
            shadow.keys = keys;
        }
    }
    Ok(())
}
