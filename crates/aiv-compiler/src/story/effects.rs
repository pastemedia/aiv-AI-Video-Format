//! Authoring shortcuts compile to bounded, independently seekable tracks.
use super::*;
type Point = [f64; 2];

#[derive(Clone, Deserialize)]
#[serde(untagged)]
pub(super) enum Shadow {
    Toggle(bool),
    Style(Style),
}
#[derive(Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Style {
    offset: Option<Point>,
    blur: Option<f64>,
    color: Option<String>,
    opacity: Option<f64>,
}
impl Shadow {
    pub fn emit(&self, out: &mut String) -> Result<()> {
        let default = Style::default();
        let style = match self {
            Self::Toggle(false) => return Ok(()),
            Self::Toggle(true) => &default,
            Self::Style(s) => s,
        };
        writeln!(
            out,
            "    Shadow: {} {} {} {}",
            pair(style.offset.unwrap_or([6., 9.]))?,
            num(style.blur.unwrap_or(10.))?,
            color(style.color.as_deref().unwrap_or("#000000"))?,
            scalar(3, style.opacity.unwrap_or(0.45))?
        )?;
        Ok(())
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Preset {
    id: String,
    keys: Vec<Key>,
}

fn builtin(id: &str) -> Option<Vec<Key>> {
    let scale = |at, v| Key {
        at,
        scale: Some(v),
        ..Default::default()
    };
    let shift = |at, x, y| Key {
        at,
        center: Some([x, y]),
        ..Default::default()
    };
    Some(match id {
        "pulse" => vec![
            scale(0.25, 1.14),
            scale(0.5, 1.),
            scale(0.75, 1.14),
            scale(1., 1.),
        ],
        "pop" => vec![scale(0., 0.05), scale(0.2, 1.15), scale(0.34, 1.)],
        "spin" => vec![Key {
            at: 1.,
            rotation: Some(360.),
            ease: Some("linear".into()),
            ..Default::default()
        }],
        "float" => vec![
            shift(0.25, 0., -24.),
            shift(0.75, 0., 24.),
            shift(1., 0., 0.),
        ],
        "shake" => (1..=8)
            .map(|i| {
                shift(
                    i as f64 / 8.,
                    if i == 8 {
                        0.
                    } else if i % 2 == 1 {
                        10.
                    } else {
                        -10.
                    },
                    0.,
                )
            })
            .collect(),
        _ => return None,
    })
}

fn add(a: Point, b: Point) -> Point {
    [a[0] + b[0], a[1] + b[1]]
}
fn key_mask(k: &Key) -> u8 {
    u8::from(k.center.is_some())
        | (u8::from(k.rotation.is_some()) << 1)
        | (u8::from(k.scale.is_some()) << 2)
        | (u8::from(k.opacity.is_some()) << 3)
}
fn mask(keys: &[Key]) -> u8 {
    keys.iter().fold(0, |v, k| v | key_mask(k))
}

pub(super) fn animate(l: &mut Layer, presets: &[Preset], default: Point, len: u64) -> Result<()> {
    if l.path.is_none() && l.preset.is_none() {
        return Ok(());
    }
    ensure!(
        len > 0 && l.delay.unwrap_or(0.) == 0.,
        "path and preset need positive duration and no copy delay"
    );
    ensure!(
        l.keys.len() <= 128
            && l.keys.windows(2).all(|w| w[0].at < w[1].at)
            && l.keys.iter().all(|k| key_mask(k) != 0),
        "use ordered, nonempty keys"
    );
    let mut occupied = mask(&l.keys);
    if let Some(points) = l.path.take() {
        ensure!(
            l.center.is_none() && occupied & 1 == 0 && l.walk_path.is_none(),
            "path replaces center, center keys and walkPath"
        );
        ensure!((2..=17).contains(&points.len()), "path needs 2–17 points");
        for p in &points {
            pair(*p)?;
        }
        l.center = Some(points[0]);
        // Uniform Catmull-Rom interpolation passes through every supplied waypoint.
        let segments = points.len() - 1;
        let steps = if segments == 1 {
            1
        } else {
            8.min(len as usize / segments)
        };
        ensure!(steps > 0, "path needs at least one millisecond per segment");
        for i in 0..segments {
            let [a, b, c, d] = [
                points[i.saturating_sub(1)],
                points[i],
                points[i + 1],
                points[(i + 2).min(segments)],
            ];
            for j in 1..=steps {
                let t = j as f64 / steps as f64;
                let p = if j == steps {
                    c
                } else {
                    std::array::from_fn(|k| {
                        b[k] + 0.5
                            * t
                            * ((c[k] - a[k])
                                + t * ((2. * a[k] - 5. * b[k] + 4. * c[k] - d[k])
                                    + t * (3. * (b[k] - c[k]) + d[k] - a[k])))
                    })
                };
                l.keys.push(Key {
                    at: len as f64 * (i * steps + j) as f64 / (steps * segments) as f64 / 1000.,
                    center: Some(p),
                    path_linear: true,
                    ..Default::default()
                });
            }
        }
        occupied |= 1;
    }
    if let Some(id) = l.preset.take() {
        let keys = builtin(&id)
            .or_else(|| presets.iter().find(|p| p.id == id).map(|p| p.keys.clone()))
            .with_context(|| format!("unknown preset {id}"))?;
        ensure!(
            occupied & mask(&keys) == 0,
            "preset {id} conflicts with path or keys on the same property"
        );
        let origin = l.center.unwrap_or(default);
        let scale = l.scale.unwrap_or(1.);
        let rot = l.rotation.unwrap_or(0.);
        let alpha = l.opacity.unwrap_or(1.);
        for mut k in keys {
            k.center = k.center.map(|v| add(origin, v));
            k.rotation = k.rotation.map(|v| rot + v);
            k.scale = k.scale.map(|v| scale * v);
            k.opacity = k.opacity.map(|v| alpha * v);
            if k.at == 0. {
                l.center = k.center.or(l.center);
                l.rotation = k.rotation.or(l.rotation);
                l.scale = k.scale.or(l.scale);
                l.opacity = k.opacity.or(l.opacity);
            } else {
                k.at *= len as f64 / 1000.;
                l.keys.push(k);
            }
        }
    }
    l.keys.sort_by(|a, b| a.at.total_cmp(&b.at));
    for k in &mut l.keys {
        k.at = ms(k.at)? as f64 / 1000.;
    }
    let mut merged: Vec<Key> = vec![];
    for k in l.keys.drain(..) {
        if let Some(last) = merged.last_mut()
            && last.at == k.at
        {
            ensure!(
                key_mask(last) & key_mask(&k) == 0
                    && (last.path_linear
                        || k.path_linear
                        || last.ease.as_deref().unwrap_or("smooth")
                            == k.ease.as_deref().unwrap_or("smooth")),
                "coincident keys need distinct properties and matching ease"
            );
            if last.path_linear {
                last.ease = k.ease;
            }
            last.path_linear |= k.path_linear;
            last.center = k.center.or(last.center);
            last.scale = k.scale.or(last.scale);
            last.rotation = k.rotation.or(last.rotation);
            last.opacity = k.opacity.or(last.opacity);
        } else {
            merged.push(k);
        }
    }
    ensure!(merged.len() <= 128, "animation exceeds 128 keys");
    l.keys = merged;
    Ok(())
}
pub(super) fn prepare(story: &mut Story, size: [u32; 2]) -> Result<()> {
    ensure!(story.presets.len() <= 64, "maximum 64 presets");
    let mut ids = BTreeSet::new();
    for p in &story.presets {
        ensure!(
            ids.insert(name(Some(&p.id), "", 0)?) && builtin(&p.id).is_none(),
            "duplicate or reserved preset {}",
            p.id
        );
        ensure!(
            (1..=64).contains(&p.keys.len()) && p.keys.windows(2).all(|w| w[0].at < w[1].at),
            "preset needs 1–64 ordered keys"
        );
        for k in &p.keys {
            ensure!(
                (0.0..=1.).contains(&k.at)
                    && key_mask(k) != 0
                    && matches!(k.ease.as_deref(), None | Some("linear" | "smooth")),
                "preset times must be 0–1 with animated properties"
            );
            if let Some(v) = k.scale {
                scalar(2, v)?;
            }
            if let Some(v) = k.opacity {
                scalar(3, v)?;
            }
            if let Some(v) = k.center {
                pair(v)?;
            }
            if let Some(v) = k.rotation {
                num(v)?;
            }
        }
    }
    let mut total = 0;
    for (i, s) in story.scenes.iter_mut().enumerate() {
        total += s.layers.len();
        ensure!(total <= 4096, "story exceeds 4096 expanded layers");
        for (j, l) in s.layers.iter_mut().enumerate() {
            let len = ms(l.end.unwrap_or(s.duration))?.saturating_sub(ms(l.start.unwrap_or(0.))?);
            let origin = if l.parent.is_some() {
                [0., 0.]
            } else {
                size.map(|v| v as f64 / 2.)
            };
            animate(l, &story.presets, origin, len)
                .with_context(|| format!("scenes[{i}].layers[{j}]"))?;
        }
    }
    Ok(())
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Particle {
    Rain,
    Snow,
    Fireflies,
    Sparks,
    Confetti,
}

pub(super) fn particles(l: &mut Layer, size: [u32; 2], duration: u64) -> Result<Vec<Layer>> {
    use Particle::*;
    let effect = l.effect.take().context("particles require effect")?;
    let count = l.amount.take().unwrap_or(36);
    ensure!(
        (1..=128).contains(&count) && duration >= 50,
        "use 1–128 particles and at least 50 ms"
    );
    let mut seed = l.seed.take().unwrap_or(1);
    let mut rand = || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        seed as f64 / 4294967296.
    };
    let [w, h] = l.size.take().unwrap_or(size.map(f64::from));
    positive(w)?;
    positive(h)?;
    let tint = l.color.take();
    let mut parts = Vec::new();
    for _ in 0..count {
        let (u, v, z) = (rand(), rand(), rand());
        let x = (u - 0.5) * w;
        let y = (v - 0.5) * h;
        let mut p = Layer {
            kind: "circle".into(),
            ..Default::default()
        };
        let (from, to, color) = match effect {
            Rain => {
                p.kind = "pill".into();
                p.size = Some([1. + z, 15. + 22. * z]);
                p.rotation = Some(10.);
                (
                    [x + w * 0.08, -h * 0.55],
                    [x - w * 0.08, h * 0.55],
                    "#AEDEFF",
                )
            }
            Snow => {
                p.radius = Some(1.5 + z * 4.);
                ([x, y - h * 0.42], [x + w * 0.09, y + h * 0.48], "#EFFBFF")
            }
            Fireflies => {
                p.radius = Some(1.5 + z * 3.);
                (
                    [x, y],
                    [x + 60. * (rand() - 0.5), y - 30. - 60. * z],
                    "#FFEF94",
                )
            }
            Sparks => {
                p.radius = Some(1. + z * 4.);
                ([0., 0.], [x, -(0.1 + v) * h * 0.5], "#FFAD42")
            }
            Confetti => {
                p.kind = "rect".into();
                p.size = Some([5. + z * 5., 10. + z * 8.]);
                p.rotation = Some(360. * rand());
                (
                    [x, -h * 0.55],
                    [x + 60. * (rand() - 0.5), h * 0.55],
                    ["#FFC859", "#EF577A", "#50DEDA", "#C8A9FF"][(rand() * 4.) as usize],
                )
            }
        };
        let (start, len) = match effect {
            Rain | Confetti => {
                let len = (duration as f64 * (0.33 + 0.32 * z)).round() as u64;
                ((rand() * (duration - len) as f64) as u64, len)
            }
            Sparks => {
                let start = (rand() * duration as f64 * 0.25) as u64;
                (start, duration - start)
            }
            _ => (0, duration),
        };
        p.center = Some(from);
        p.start = Some(start as f64 / 1000.);
        p.end = Some((start + len) as f64 / 1000.);
        p.color = Some(tint.clone().unwrap_or_else(|| color.into()));
        p.opacity = Some(0.45 + 0.55 * z);
        if matches!(effect, Fireflies) {
            p.opacity = Some(0.);
        } else {
            p.fade = Some([len as f64 * 0.00008, len as f64 * 0.0002]);
        }
        for j in 1..=6 {
            let t = j as f64 / 6.;
            let mut point = std::array::from_fn(|k| from[k] + t * (to[k] - from[k]));
            if matches!(effect, Sparks) {
                point[1] -= h * 0.75 * t * (1. - t);
            }
            if matches!(effect, Fireflies | Snow | Confetti) {
                point[0] += (8. + 20. * z)
                    * (t * std::f64::consts::TAU).sin()
                    * if v < 0.5 { -1. } else { 1. };
            }
            p.keys.push(Key {
                at: t * len as f64 / 1000.,
                center: Some(point),
                opacity: if matches!(effect, Fireflies) {
                    Some(if j == 6 { 0. } else { 0.28 + 0.72 * rand() })
                } else {
                    None
                },
                rotation: if matches!(effect, Confetti) {
                    Some(p.rotation.unwrap() + t * (360. + z * 540.))
                } else {
                    None
                },
                ease: Some("linear".into()),
                ..Default::default()
            });
        }
        parts.push(p);
    }
    Ok(parts)
}
