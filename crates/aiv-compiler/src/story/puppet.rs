//! Small authoring rigs lower to ordinary parented SVG and image tracks.
use super::*;
mod stock;
type Point = [f64; 2];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Definition {
    id: String,
    base: Option<String>,
    parts: Vec<Part>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Part {
    id: String,
    asset: String,
    parent: Option<String>,
    center: Option<Point>,
    pivot: Option<Point>,
    size: Option<Point>,
    motion: Option<Motion>,
}
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Motion {
    Still,
    Nod,
    Wag,
    Spin,
    Roll,
    Step,
    Opposite,
    Flap,
}

fn infer(id: &str) -> Motion {
    match id {
        "tail" => Motion::Wag,
        "head" => Motion::Nod,
        "rotor" | "propeller" => Motion::Spin,
        "wheel" | "frontWheel" | "rearWheel" => Motion::Roll,
        "leftLeg" | "frontLeg" | "farRearLeg" => Motion::Step,
        "rightLeg" | "rearLeg" | "farFrontLeg" => Motion::Opposite,
        "wing" | "leftWing" | "rightWing" => Motion::Flap,
        _ => Motion::Still,
    }
}

pub(super) fn validate(defs: &[Definition]) -> Result<()> {
    ensure!(defs.len() <= 64, "maximum 64 rigs");
    let mut ids = BTreeSet::new();
    for d in defs {
        ensure!(
            ids.insert(name(Some(&d.id), "", 0)?) && !stock::NAMES.contains(&d.id.as_str()),
            "duplicate or reserved rig {}",
            d.id
        );
        ensure!(
            (1..=32).contains(&d.parts.len()),
            "rig {} needs 1–32 parts",
            d.id
        );
        let mut parts = if let Some(base) = &d.base {
            stock::parts(base, illustration::Palette::Coastal)?
        } else {
            vec![]
        };
        customize(&mut parts, d)?;
        for part in &parts {
            let mut next = part.layer.parent.as_ref();
            let mut seen = BTreeSet::new();
            while let Some(id) = next {
                ensure!(seen.insert(id), "rig {} has a parent cycle at {id}", d.id);
                next = parts
                    .iter()
                    .find(|p| p.layer.id.as_ref() == Some(id))
                    .with_context(|| format!("rig {} missing parent {id}", d.id))?
                    .layer
                    .parent
                    .as_ref();
            }
        }
    }
    Ok(())
}

struct Joint {
    layer: Layer,
    svg: Option<String>,
    motion: Motion,
}

fn customize(parts: &mut Vec<Joint>, d: &Definition) -> Result<()> {
    let mut ids = BTreeSet::new();
    for p in &d.parts {
        ensure!(
            ids.insert(name(Some(&p.id), "", 0)?),
            "duplicate rig part {}",
            p.id
        );
        name(Some(&p.asset), "", 0)?;
        if let Some(parent) = &p.parent {
            name(Some(parent), "", 0)?;
        }
        for point in p.center.into_iter().chain(p.pivot) {
            pair(point)?;
        }
        if let Some(size) = p.size {
            for n in size {
                positive(n)?;
            }
        }
        let slot = parts
            .iter()
            .position(|q| q.layer.id.as_ref() == Some(&p.id));
        let idx = if let Some(i) = slot {
            i
        } else {
            ensure!(p.size.is_some(), "rig part {} requires size", p.id);
            parts.push(Joint {
                layer: Layer {
                    id: Some(p.id.clone()),
                    kind: "image".into(),
                    ..Default::default()
                },
                svg: None,
                motion: infer(&p.id),
            });
            parts.len() - 1
        };
        let q = &mut parts[idx];
        q.svg = None;
        q.motion = p.motion.unwrap_or(q.motion);
        let l = &mut q.layer;
        l.asset = Some(p.asset.clone());
        if let Some(parent) = &p.parent {
            l.parent = Some(parent.clone());
        }
        l.center = p.center.or(l.center);
        l.size = p.size.or(l.size);
        let [w, h] = l.size.unwrap();
        l.pivot = p.pivot.or(l.pivot).or_else(|| match q.motion {
            Motion::Step | Motion::Opposite => Some([0., -h * 0.4]),
            Motion::Wag | Motion::Nod => Some([0., h * 0.35]),
            Motion::Flap => Some([
                if p.id == "rightWing" {
                    -w * 0.4
                } else {
                    w * 0.4
                },
                0.,
            ]),
            _ => None,
        });
    }
    Ok(())
}

pub(super) fn expand(
    story: &Story,
    instance: &Layer,
    canvas: [u32; 2],
    len: u64,
    artwork: &mut rig::human::Artwork,
) -> Result<Vec<Layer>> {
    ensure!(
        instance.asset.is_none() && instance.size.is_none() && instance.pivot.is_none(),
        "rig instances use scale instead of asset, size or pivot"
    );
    let id = instance.rig.as_deref().context("missing rig name")?;
    let palette = story.illustration.unwrap_or(illustration::Palette::Coastal);
    let mut joints = if let Some(def) = story.rigs.iter().find(|d| d.id == id) {
        let mut parts = match &def.base {
            Some(base) => stock::parts(base, palette)?,
            None => vec![],
        };
        customize(&mut parts, def)?;
        parts
    } else {
        stock::parts(id, palette)?
    };
    let start = instance.center.unwrap_or(canvas.map(|v| v as f64 / 2.))[0];
    let mut previous = start;
    let mut distance = 0.;
    for [x, _] in instance.keys.iter().filter_map(|k| k.center) {
        distance += (x - previous).abs();
        previous = x;
    }
    let scale = instance.scale.unwrap_or(1.);
    ensure!(scale > 0., "rig scale must be positive");
    let cycles = instance.cycles.unwrap_or_else(|| {
        if distance > 0.
            && joints
                .iter()
                .any(|p| matches!(p.motion, Motion::Step | Motion::Opposite))
        {
            (distance / (120. * scale)).round().clamp(1., 16.) as u32
        } else {
            len.div_ceil(900).clamp(1, 16) as u32
        }
    });
    ensure!(
        (1..=16).contains(&cycles),
        "use 1–16 cycles per rig instance"
    );
    for joint in &mut joints {
        let l = &mut joint.layer;
        if let Some(svg) = joint.svg.take() {
            let key = format!("Rig_{}", &aiv_container::hash(svg.as_bytes())[..32]);
            artwork.entry(key.clone()).or_insert(svg);
            l.asset = Some(key);
        }
        let turn = |at: f64, angle: f64| Key {
            at,
            rotation: Some(angle),
            ease: Some("linear".into()),
            ..Default::default()
        };
        match joint.motion {
            Motion::Still => {}
            Motion::Spin => l.keys.push(turn(len as f64 / 1000., 360. * cycles as f64)),
            Motion::Roll => {
                // Keep the contact patch stationary on horizontal runs, including
                // reverse travel. Each segment follows the root's position easing.
                let radius = l.size.unwrap()[1] * 0.5 * instance.scale.unwrap_or(1.);
                ensure!(
                    radius > 0. && !instance.keys.iter().any(|k| k.scale.is_some()),
                    "rolling wheels need a constant positive scale"
                );
                for key in &instance.keys {
                    if let Some([x, _]) = key.center {
                        let mut k = turn(key.at, ((x - start) / radius).to_degrees());
                        if !key.path_linear {
                            k.ease = key.ease.clone();
                        }
                        l.keys.push(k);
                    }
                }
            }
            Motion::Step | Motion::Opposite => {
                if distance == 0. && instance.cycles.is_none() {
                    continue;
                }
                let steps = 8 * u64::from(cycles);
                ensure!(len >= steps, "rig duration too short for cycles");
                let [x, y] = l.center.unwrap_or_default();
                let length = l.size.unwrap()[1] * 0.5 - l.pivot.unwrap()[1];
                ensure!(length > 0., "step pivot must sit above the foot");
                let stride = if distance > 0. {
                    distance / (4. * cycles as f64 * scale)
                } else {
                    0.45 * length
                };
                let reach = stride.min(0.72 * length);
                let phase = if matches!(joint.motion, Motion::Step) {
                    0
                } else {
                    4
                };
                // Stance travels backwards at a uniform speed. On recovery
                // the paw follows a lifted arc before the next contact.
                for i in 0..=steps {
                    let u = ((i + phase) % 8) as f64 / 4.;
                    let (swing, lift) = if u <= 1. {
                        (2. * u - 1., 0.)
                    } else {
                        let t = std::f64::consts::PI * (u - 1.);
                        (t.cos(), 0.23 * length * t.sin())
                    };
                    let angle = (reach * swing / length).asin();
                    let center = [x, y + length * (1. - angle.cos()) - lift];
                    if i == 0 {
                        l.center = Some(center);
                        l.rotation = Some(angle.to_degrees());
                    } else {
                        l.keys.push(Key {
                            center: Some(center),
                            ..turn((len * i / steps) as f64 / 1000., angle.to_degrees())
                        });
                    }
                }
            }
            motion => {
                let steps = 8 * u64::from(cycles);
                ensure!(len >= steps, "rig duration too short for cycles");
                let angle = match motion {
                    Motion::Nod => 6.,
                    Motion::Wag => 23.,
                    Motion::Flap => {
                        if l.id.as_deref() == Some("rightWing") {
                            32.
                        } else {
                            -32.
                        }
                    }
                    _ => unreachable!(),
                };
                for i in 0..=steps {
                    let t = i as f64 * std::f64::consts::FRAC_PI_4;
                    let a = angle * t.sin();
                    if i == 0 {
                        l.rotation = Some(a);
                    } else {
                        l.keys.push(turn((len * i / steps) as f64 / 1000., a));
                    }
                }
            }
        }
    }
    Ok(joints.into_iter().map(|j| j.layer).collect())
}
