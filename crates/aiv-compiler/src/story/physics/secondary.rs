use super::*;
use std::f64::consts::TAU;

// Vertical fabric strips share a damped transverse spring chain. The first
// strip stays on the pole. Wind drives a travelling gust down the free edge.
pub(in crate::story) fn cloth(l: &mut Layer, len: u64) -> Result<Vec<Layer>> {
    ensure!(
        (16..=12000).contains(&len)
            && l.pivot.is_none()
            && l.shadow.is_none()
            && l.mask.is_none()
            && l.blend.is_none()
            && l.clip.is_none(),
        "cloth requires a plain 16 ms–12 s rectangle"
    );
    let [w, h] = l.size.take().context("cloth needs size")?;
    positive(w)?;
    positive(h)?;
    let tint = l.color.take();
    let gradient = l.gradient.take();
    const N: usize = 20;
    let dx = w / N as f64;
    let mut strips: Vec<_> = (0..N)
        .map(|i| Layer {
            kind: "rect".into(),
            size: Some([dx + 0.5, h]),
            center: Some([(i as f64 + 0.5) * dx - w / 2., 0.]),
            color: tint.clone(),
            gradient: gradient.clone(),
            ..Default::default()
        })
        .collect();
    let mut y = [0.; N];
    let mut speed = [0.; N];
    let n = len.div_ceil(70).min(128);
    let mut clock = 0;
    for frame in 1..=n {
        let end = frame * len / n;
        while clock < end {
            let step = (end - clock).min(8);
            let dt = step as f64 / 1000.;
            let t = clock as f64 / 1000.;
            for i in 1..N {
                let u = i as f64 / (N - 1) as f64;
                let gust = (TAU * (1.35 * t - u)).sin() + 0.36 * (TAU * (2.1 * t - u * 1.4)).sin();
                let tension = y[i - 1] + y[(i + 1).min(N - 1)] - 2. * y[i];
                speed[i] += dt
                    * (320. * tension - 48. * y[i] - 6. * speed[i]
                        + u * (1.3 + 12. * l.breeze * gust));
            }
            for i in 1..N {
                y[i] += dt * speed[i];
            }
            clock = end.min(clock + step);
        }
        for (i, strip) in strips.iter_mut().enumerate().skip(1) {
            strip.keys.push(Key {
                at: end as f64 / 1000.,
                center: Some([strip.center.unwrap()[0], h * y[i]]),
                ..Default::default()
            });
        }
    }
    Ok(strips)
}

pub(super) fn water(
    layers: &mut Vec<Layer>,
    q: &Water,
    [w, h]: Point,
    len: u64,
    hits: &[(u64, f64, f64)],
) -> Result<()> {
    let level = q.level;
    let tint = color(q.color.as_deref().unwrap_or("#2CACC1"))?.to_owned();
    layers.push(Layer {
        id: Some("waterPool".into()),
        kind: "rect".into(),
        size: Some([w, h - level]),
        center: Some([w / 2., (level + h) / 2.]),
        color: Some(tint.clone()),
        gradient: Some("#113C69".into()),
        opacity: Some(0.76),
        depth: 100,
        ..Default::default()
    });
    let dx = w / 18.;
    let amp = (h * 0.01).min((h - level) * 0.2);
    let n = len.div_ceil(120).min(128);
    for i in 0..=18 {
        let x = i as f64 * dx;
        let surface = |t: u64| {
            let mut wave = amp * (TAU * (t as f64 / 1900. + x / w * 3.)).sin();
            for &(at, origin, v) in hits {
                let age = (t as f64 - at as f64) / 1000. - (x - origin).abs() / 450.;
                if age > 0. {
                    wave -= amp * (v / 220.).min(4.) * (TAU * age * 2.5).sin() * (-age * 3.).exp();
                }
            }
            [x, level + wave]
        };
        let mut crest = Layer {
            id: Some(format!("waterWave{i}")),
            kind: "ellipse".into(),
            center: Some(surface(0)),
            size: Some([dx * 1.75, amp * 3.]),
            color: Some(tint.clone()),
            gradient: Some("#A8F6F0".into()),
            opacity: Some(0.82),
            depth: 101,
            ..Default::default()
        };
        for k in 1..=n {
            let t = k * len / n;
            crest.keys.push(Key {
                at: t as f64 / 1000.,
                center: Some(surface(t)),
                ..Default::default()
            });
        }
        layers.push(crest);
    }
    for (i, &(at, x, v)) in hits.iter().enumerate() {
        let span = (len - at).min(550);
        if span < 40 {
            continue;
        }
        for j in 0..8 {
            let side = (j as f64 - 3.5) / 3.5;
            let mut splash = Layer {
                id: Some(format!("splash{i}_{j}")),
                kind: "circle".into(),
                radius: Some(2. + (j % 3) as f64),
                center: Some([x, level]),
                start: Some(at as f64 / 1000.),
                end: Some((at + span) as f64 / 1000.),
                color: Some("#C0F5FF".into()),
                fade: Some([0., span as f64 / 2000.]),
                depth: 102,
                ..Default::default()
            };
            for k in 1..=6 {
                let t = (k * span / 6) as f64 / 1000.;
                splash.keys.push(Key {
                    at: t,
                    center: Some([
                        x + side * 230. * t,
                        level + t * (490. * t - (v * 0.45).min(300.) * (1. - side.abs() * 0.38)),
                    ]),
                    ease: Some("linear".into()),
                    ..Default::default()
                });
            }
            layers.push(splash);
        }
    }
    Ok(())
}
