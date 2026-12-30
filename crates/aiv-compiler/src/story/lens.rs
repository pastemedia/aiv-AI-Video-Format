//! Project parallel artwork planes to ordinary, seekable parent tracks.
use super::*;
use aiv_assets::optics::Exposure;
mod cinema;
use std::collections::BTreeMap;

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "lowercase")]
enum Lighting {
    Golden,
    Moonlight,
    Studio,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Lens {
    preset: Option<cinema::Preset>,
    #[serde(rename = "focusTo")]
    focus_to: Option<f64>,
    #[serde(default)]
    orbit: f64,
    #[serde(default)]
    shutter: f64,
    #[serde(default)]
    rays: f64,
    #[serde(default)]
    fog: f64,
    #[serde(default)]
    travel: [f64; 3],
    #[serde(default)]
    focus: f64,
    #[serde(default)]
    aperture: f64,
    lighting: Option<Lighting>,
}

pub(super) fn plane_id(z: f64) -> String {
    format!("lensPlane{}", z.to_bits())
}

impl Lens {
    pub(super) fn plane(&self, z: f64, canvas: [u32; 2], len: u64) -> Result<Layer> {
        let dolly = self.travel[2];
        ensure!(
            (-0.75..=10.).contains(&z) && 1. + z - dolly >= 0.2,
            "z must be -0.75 to 10 and stay at least 0.2 ahead of the lens"
        );
        let sample = |t| self.project(z, canvas, t);
        ensure!(
            sample(1.).1 > 0. && sample(1.).1 <= 5.,
            "orbit crosses the near plane"
        );
        let (center, scale) = sample(0.);
        let mut plane = Layer {
            kind: "group".into(),
            center: Some(center),
            scale: Some(scale),
            ..Default::default()
        };
        if self.travel != [0.; 3] || self.orbit != 0. {
            let n = len.min(48);
            for i in 1..=n {
                let at = len * i / n;
                let u = at as f64 / len as f64;
                let (point, k) = sample(u * u * (3. - 2. * u));
                plane.keys.push(Key {
                    at: at as f64 / 1000.,
                    center: Some(point),
                    scale: Some(k),
                    ease: Some("linear".into()),
                    ..Default::default()
                });
            }
        }
        Ok(plane)
    }
}

struct Bake<'a> {
    originals: &'a [Artwork],
    output: &'a mut Assets,
    used: &'a mut BTreeSet<String>,
    cache: BTreeMap<(String, Exposure), (String, [f64; 2])>,
    budget: u32,
}
impl Bake<'_> {
    fn data(&self, alias: &str) -> Result<Vec<u8>> {
        let art = self
            .originals
            .iter()
            .find(|a| a.id == alias)
            .context("lens blur and cast need inline SVG or PNG art")?;
        let data = match (&art.svg, &art.png) {
            (Some(svg), None) => svg.as_bytes().to_vec(),
            (None, Some(png)) => STANDARD.decode(png)?,
            _ => bail!("expected one SVG or PNG"),
        };
        Ok(data)
    }
    fn dimensions(&self, alias: &str) -> Result<[f64; 2]> {
        Ok(aiv_assets::image_size(&self.data(alias)?)?.map(f64::from))
    }
    fn image(&mut self, alias: &str, radius: u32, shade: bool) -> Result<(String, [f64; 2])> {
        self.exposure(
            alias,
            Exposure {
                radius,
                shade,
                ..Default::default()
            },
        )
    }
    fn exposure(&mut self, alias: &str, effect: Exposure) -> Result<(String, [f64; 2])> {
        let key = (alias.to_owned(), effect);
        if let Some(v) = self.cache.get(&key) {
            return Ok(v.clone());
        }
        let data = self.data(alias)?;
        let (bytes, size) = aiv_assets::optics::expose(&data, effect, &mut self.budget)?;
        let id = format!("Lens_{}", &aiv_container::hash(&bytes)[..32]);
        self.output.entry(id.clone()).or_insert(bytes);
        self.used.insert(alias.into());
        let mut ratio = size.map(|n| n as f64 / (n - 2 * effect.padding()) as f64);
        if effect.mirror > 0 {
            ratio[1] *= 2.;
        }
        self.cache.insert(key, (id.clone(), ratio));
        Ok((id, ratio))
    }
}

pub(super) fn prepare(story: &mut Story, size: [u32; 2]) -> Result<()> {
    let mut bake = Bake {
        originals: &story.art,
        output: &mut story.generated,
        used: &mut story.processed,
        cache: BTreeMap::new(),
        budget: 16_777_216,
    };
    let [w, h] = size.map(f64::from);
    for scene in &mut story.scenes {
        let Some(lens) = &mut scene.lens else {
            ensure!(
                scene
                    .layers
                    .iter()
                    .all(|l| l.z.is_none() && !l.cast && l.mirror.is_none()),
                "z and cast need a scene lens"
            );
            continue;
        };
        ensure!(scene.camera.is_none(), "lens replaces camera");
        lens.configure(size)?;
        let [dx, dy, dz] = lens.travel;
        ensure!(
            dx.abs() <= 8192. && dy.abs() <= 8192. && (-4.0..=4.).contains(&dz),
            "lens travel out of range"
        );
        ensure!(
            (-0.75..=10.).contains(&lens.focus) && (0.0..=32.).contains(&lens.aperture),
            "focus must be -0.75 to 10 and aperture 0 to 32"
        );
        for layer in &mut scene.layers {
            let Some(z) = layer.z else {
                ensure!(
                    !layer.cast && layer.mirror.is_none(),
                    "cast and mirror need z"
                );
                continue;
            };
            ensure!(
                layer.parent.is_none() && layer.parallax.is_none() && !layer.fixed,
                "z needs a root without fixed or parallax"
            );
            if layer.kind != "image" {
                ensure!(
                    !layer.cast && layer.mirror.is_none(),
                    "cast and mirror need an image"
                );
                continue;
            }
            let blur = (lens.aperture * (1. / (1. + z) - 1. / (1. + lens.focus)).abs())
                .round()
                .min(48.) as u32;
            let sequence = lens.focus_to.is_some() || lens.shutter > 0. || layer.mirror.is_some();
            if blur == 0 && !layer.cast && !sequence {
                continue;
            }
            let alias = layer.asset.clone().context("lens image needs asset")?;
            let [a, b] = layer.size.context("lens image needs size")?;
            if layer.cast {
                ensure!(
                    layer.shadow.is_none() && layer.mask.is_none() && layer.clip.is_none(),
                    "cast replaces shadow and requires an unmasked image"
                );
                let (id, [rx, ry]) = bake.image(&alias, blur.max(7), true)?;
                let span = b * 0.16;
                let (from, to) = match lens.lighting.unwrap_or(Lighting::Studio) {
                    Lighting::Golden => (1.5, 0.5),
                    Lighting::Moonlight => (-0.8, -1.4),
                    Lighting::Studio => (0.65, -0.65),
                };
                let len = ms(layer.end.unwrap_or(scene.duration))?
                    .saturating_sub(ms(layer.start.unwrap_or_default())?);
                ensure!(
                    layer.delay.is_none() && len > 0,
                    "cast needs a positive span without copy delay"
                );
                let pivot = layer.pivot.unwrap_or_default();
                let offset = |x: f64| [span * x - pivot[0], span * 0.8 - pivot[1]];
                layer.shade = Some(Box::new(Layer {
                    kind: "image".into(),
                    asset: Some(id),
                    size: Some([a * rx, b * ry]),
                    center: Some(offset(from)),
                    opacity: Some(0.34),
                    keys: vec![Key {
                        at: len as f64 / 1000.,
                        center: Some(offset(to)),
                        ..Default::default()
                    }],
                    ..Default::default()
                }));
            }
            if sequence {
                lens.sequence(
                    layer,
                    &mut bake,
                    size,
                    scene.duration,
                    story.fps.unwrap_or(30),
                )?;
            } else if blur > 0 {
                let (id, [rx, ry]) = bake.image(&alias, blur, false)?;
                layer.asset = Some(id);
                layer.size = Some([a * rx, b * ry]);
            }
        }
        lens.air(&mut scene.layers, &mut bake, size, scene.duration)?;
        if let Some(style) = lens.lighting {
            let (color, x, filter) = match style {
                Lighting::Golden => ("#FFAF55", 0.16, Some("sunset")),
                Lighting::Moonlight => ("#89BFFF", 0.82, Some("teal")),
                Lighting::Studio => ("#FFF7DF", 0.32, None),
            };
            scene.grade.get_or_insert(aiv_ir::Grade {
                filter: filter.map(str::to_owned),
                vignette: 0.22,
                ..Default::default()
            });
            scene.layers.push(Layer {
                kind: "light".into(),
                id: Some("lensLight".into()),
                fixed: true,
                depth: 85,
                color: Some(color.into()),
                opacity: Some(0.28),
                center: Some([w * x, h * 0.12]),
                size: Some([w * 1.2, h * 1.5]),
                keys: vec![Key {
                    at: scene.duration,
                    center: Some([w * (x + 0.18), h * 0.23]),
                    ..Default::default()
                }],
                ..Default::default()
            });
        }
    }
    Ok(())
}
