use super::*;

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "lowercase")]
pub(super) enum Preset {
    Reveal,
    Orbit,
    Drift,
}

fn smooth(t: f64) -> f64 {
    t * t * (3. - 2. * t)
}

impl Lens {
    pub(super) fn configure(&mut self, size: [u32; 2]) -> Result<()> {
        if let Some(preset) = self.preset {
            let (travel, angle, lighting) = match preset {
                Preset::Reveal => ([0., 0., 0.18], 0., Lighting::Golden),
                Preset::Orbit => ([0.; 3], 24., Lighting::Studio),
                Preset::Drift => ([size[0] as f64 * 0.09, 0., 0.], 0., Lighting::Moonlight),
            };
            if self.travel == [0.; 3] {
                self.travel = travel;
            }
            if self.orbit == 0. {
                self.orbit = angle;
            }
            self.lighting.get_or_insert(lighting);
        }
        ensure!(
            self.orbit.abs() <= 45.
                && [self.shutter, self.rays, self.fog]
                    .iter()
                    .all(|v| (0.0..=1.).contains(v)),
            "orbit must be within ±45 degrees and shutter, rays, fog within 0–1"
        );
        if let Some(end) = self.focus_to {
            ensure!(
                (-0.75..=10.).contains(&end) && self.aperture > 0.,
                "focusTo needs a depth from -0.75 to 10 and positive aperture"
            );
        }
        Ok(())
    }

    // A horizontal orbit about the initial focus plane. Artwork continues
    // facing the camera, so the original silhouettes are never sheared.
    pub(super) fn project(&self, z: f64, size: [u32; 2], t: f64) -> ([f64; 2], f64) {
        let [x, y] = size.map(|v| v as f64 / 2.);
        let [dx, dy, dz] = self.travel;
        let (sin, cos) = (self.orbit * t).to_radians().sin_cos();
        let k = 1. / (1. + z - t * dz + (z - self.focus) * (cos - 1.));
        (
            [
                x - (x + t * dx + x * (z - self.focus) * sin) * k,
                y - (y + t * dy) * k,
            ],
            k,
        )
    }

    pub(super) fn sequence(
        &self,
        l: &mut Layer,
        bake: &mut Bake,
        size: [u32; 2],
        duration: f64,
        fps: u32,
    ) -> Result<()> {
        ensure!(
            l.delay.is_none()
                && l.mask.is_none()
                && l.clip.is_none()
                && l.blend.is_none()
                && l.shadow.is_none()
                && l.color.is_none()
                && l.gradient.is_none(),
            "lens sequences require plain images without delay, mask, clip, blend or shadow"
        );
        let mirror = l.mirror.unwrap_or(0.);
        ensure!((0.0..=1.).contains(&mirror), "mirror must be 0–1");
        let mirror = (mirror * 255.).round() as u8;
        let alias = l.asset.as_ref().context("missing lens art")?;
        let dim = l.size.context("missing size")?;
        for d in dim {
            positive(d)?;
        }
        let z = l.z.context("missing depth")?;
        let start = ms(l.start.unwrap_or_default())?;
        let end = ms(l.end.unwrap_or(duration))?;
        let total = ms(duration)?;
        ensure!(start < end && end <= total, "invalid lens span");
        let len = end - start;
        let count = if self.focus_to.is_some() || self.shutter > 0. {
            (len * u64::from(fps)).div_ceil(1000).clamp(1, 32).min(len)
        } else {
            1
        };
        let pivot = l.pivot.take().unwrap_or_default();
        let mid = size.map(|n| n as f64 / 2.);
        let position = |time: f64| {
            let (origin, k) = self.project(z, size, smooth(time / total as f64));
            let p = motion::sample(l, time - start as f64, mid);
            [origin[0] + k * p[0], origin[1] + k * p[1]]
        };
        let source = if self.shutter > 0. {
            bake.dimensions(alias)?
        } else {
            [1., 1.]
        };
        let mut frames: Vec<Layer> = vec![];
        for i in 0..count {
            let a = len * i / count;
            let b = len * (i + 1) / count;
            let time = start as f64 + (a + b) as f64 / 2.;
            let u = time / total as f64;
            let f = smooth(((u - 0.18) / 0.64).clamp(0., 1.));
            let focus = self.focus + (self.focus_to.unwrap_or(self.focus) - self.focus) * f;
            let radius = (self.aperture * (1. / (1. + z) - 1. / (1. + focus)).abs())
                .round()
                .min(48.) as u32;
            let half = 500. * self.shutter / fps as f64;
            let p = position((time - half).max(start as f64));
            let q = position((time + half).min(end as f64));
            let scale = self.project(z, size, smooth(u)).1 * l.scale.unwrap_or(1.);
            let trail = std::array::from_fn(|j| {
                ((q[j] - p[j]) * source[j] / (2. * dim[j] * scale))
                    .round()
                    .clamp(-20., 20.) as i32
            });
            let effect = Exposure {
                radius,
                trail,
                mirror,
                shade: false,
            };
            let (id, ratio) = if effect == Exposure::default() {
                (alias.clone(), [1., 1.])
            } else {
                bake.exposure(alias, effect)?
            };
            if let Some(prev) = frames.last_mut()
                && prev.asset.as_ref() == Some(&id)
            {
                prev.end = Some(b as f64 / 1000.);
                continue;
            }
            frames.push(Layer {
                id: Some(format!("focus{}", frames.len() + 1)),
                kind: "image".into(),
                asset: Some(id),
                size: Some([dim[0] * ratio[0], dim[1] * ratio[1]]),
                center: Some([
                    -pivot[0],
                    -pivot[1] + if mirror > 0 { dim[1] / 2. } else { 0. },
                ]),
                start: Some(a as f64 / 1000.),
                end: Some(b as f64 / 1000.),
                ..Default::default()
            });
        }
        l.sequence = frames;
        Ok(())
    }
    pub(super) fn air(
        &self,
        layers: &mut Vec<Layer>,
        bake: &mut Bake,
        size: [u32; 2],
        duration: f64,
    ) -> Result<()> {
        let [w, h] = size.map(f64::from);
        for (name, alpha, rays) in [("lensFog", self.fog, false), ("lensRays", self.rays, true)] {
            if alpha == 0. {
                continue;
            }
            let alias = format!("Air_{name}");
            if !bake.output.contains_key(&alias) {
                bake.output
                    .insert(alias.clone(), aiv_assets::optics::atmosphere(rays)?);
            }
            let drift = if rays { 0.04 } else { -0.11 };
            layers.push(Layer {
                id: Some(name.into()),
                kind: "image".into(),
                asset: Some(alias),
                fixed: true,
                depth: 84,
                center: Some([w * (0.5 - drift), h / 2.]),
                size: Some([1.25 * w, h * 1.02]),
                opacity: Some(alpha),
                keys: vec![Key {
                    at: duration,
                    center: Some([w * (0.5 + drift), h / 2.]),
                    ..Default::default()
                }],
                ..Default::default()
            });
        }
        Ok(())
    }
}
