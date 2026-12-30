//! Author-time retiming. Prepared video keeps the portable 30 fps JPEG format.
//! Sequences retain the original still assets, including SVG and PNG alpha.
use super::*;
use aiv_assets::footage;
use std::collections::BTreeMap;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Clip {
    id: String,
    video: Option<String>,
    frames: Option<Vec<String>>,
    fps: Option<u32>,
    trim: Option<[f64; 2]>,
    speed: Option<f64>,
    #[serde(default)]
    reverse: bool,
    #[serde(default)]
    r#loop: bool,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(super) enum Placement {
    Background,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

struct Timing {
    first: usize,
    count: usize,
    // Thousandths of a frame per second.
    rate: u64,
}
impl Clip {
    pub(super) fn frames(&self) -> &[String] {
        self.frames.as_deref().unwrap_or_default()
    }
    fn validate(&self) -> Result<()> {
        name(Some(&self.id), "", 0)?;
        ensure!(
            (0.125..=8.).contains(&self.speed.unwrap_or(1.)),
            "speed must be 0.125–8"
        );
        match (&self.video, &self.frames) {
            (Some(alias), None) => {
                name(Some(alias), "", 0)?;
                ensure!(self.fps.is_none(), "fps is for image sequences");
            }
            (None, Some(frames)) => {
                ensure!((1..=256).contains(&frames.len()), "use 1–256 frame aliases");
                for id in frames {
                    name(Some(id), "", 0)?;
                }
                ensure!(
                    (1..=60).contains(&self.fps.unwrap_or(12)),
                    "sequence fps must be 1–60"
                );
                self.timing(frames.len())?;
            }
            _ => bail!("supply either video or frames"),
        }
        Ok(())
    }
    fn timing(&self, n: usize) -> Result<Timing> {
        let fps = if self.video.is_some() {
            30
        } else {
            self.fps.unwrap_or(12)
        };
        let (first, end) = if let Some([a, b]) = self.trim {
            ensure!(
                a >= 0. && b > a && b * fps as f64 <= n as f64 + 0.016,
                "trim outside source"
            );
            (
                (a * fps as f64).round() as usize,
                (b * fps as f64).round() as usize,
            )
        } else {
            (0, n)
        };
        ensure!(
            first < end && end <= n,
            "trim needs at least one source frame"
        );
        Ok(Timing {
            first,
            count: end - first,
            rate: fps as u64 * (1000. * self.speed.unwrap_or(1.)).round() as u64,
        })
    }
    fn index(&self, t: &Timing, k: usize) -> usize {
        let i = if self.r#loop {
            k % t.count
        } else {
            k.min(t.count - 1)
        };
        t.first + if self.reverse { t.count - 1 - i } else { i }
    }
    fn retime(&self, bytes: &[u8], len: u64) -> Result<([u32; 2], Vec<u8>)> {
        let (size, duration) = footage::inspect(bytes)?;
        let timing = self.timing((duration / 1600) as usize)?;
        let frames = (len * 30).div_ceil(1000);
        let indices: Vec<_> = (0..frames)
            .map(|i| self.index(&timing, (i * timing.rate / 30000) as usize))
            .collect();
        Ok((size, footage::select(bytes, &indices)?))
    }
    fn sequence(&self, l: &mut Layer, len: u64, budget: &mut usize) -> Result<()> {
        let frames = self.frames.as_ref().context("expected sequence")?;
        let timing = self.timing(frames.len())?;
        let mut start = 0;
        let mut i = 0;
        while start < len {
            *budget += 1;
            ensure!(*budget <= 4096, "sequence exceeds layer budget");
            let asset = frames[self.index(&timing, i)].clone();
            i += 1;
            let end = if !self.r#loop && i >= timing.count || timing.count == 1 {
                len
            } else {
                (i as u64 * 1_000_000).div_ceil(timing.rate).min(len)
            };
            l.sequence.push(Layer {
                id: Some(format!("frame{}", i - 1)),
                kind: "image".into(),
                asset: Some(asset),
                center: Some([0., 0.]),
                size: l.size,
                start: Some(start as f64 / 1000.),
                end: Some(end as f64 / 1000.),
                mask: l.mask.clone(),
                clip: l.clip,
                blend: l.blend.clone(),
                shadow: l.shadow.clone(),
                ..Default::default()
            });
            start = end;
        }
        l.asset = None;
        l.size = None;
        l.mask = None;
        l.clip = None;
        l.blend = None;
        l.shadow = None;
        Ok(())
    }
}

fn place(l: &mut Layer, [w, h]: [f64; 2], aspect: f64) -> Result<()> {
    let Some(placement) = l.placement.take() else {
        if l.size.is_none() {
            let width = w.min(h * aspect);
            l.size = Some([width, width / aspect]);
        }
        return Ok(());
    };
    ensure!(
        l.center.is_none() && l.parent.is_none() && l.path.is_none(),
        "placement sets the root position"
    );
    l.fixed = true;
    if matches!(placement, Placement::Background) {
        ensure!(l.size.is_none(), "background fills the canvas, omit size");
        let width = w.max(h * aspect);
        l.size = Some([width, width / aspect]);
        l.center = Some([w / 2., h / 2.]);
        l.depth = -900;
    } else {
        let width = (0.31 * w).min(0.38 * h * aspect);
        let [a, b] = *l.size.get_or_insert([width, width / aspect]);
        let inset = w.min(h) * 0.045;
        ensure!(
            a + 2. * inset <= w && b + 2. * inset <= h,
            "inset too large for canvas"
        );
        let x = inset + a / 2.;
        let y = inset + b / 2.;
        l.center = Some([
            if matches!(placement, Placement::TopLeft | Placement::BottomLeft) {
                x
            } else {
                w - x
            },
            if matches!(placement, Placement::TopLeft | Placement::TopRight) {
                y
            } else {
                h - y
            },
        ]);
        l.depth = 80;
    }
    Ok(())
}

fn span(l: &Layer, duration: f64) -> Result<u64> {
    let start = ms(l.start.unwrap_or_default())?;
    let end = ms(l.end.unwrap_or(duration))?;
    ensure!(
        start < end && end <= ms(duration)? && end - start <= 30000,
        "media must span 1–30000 ms inside its scene"
    );
    Ok(end - start)
}

pub(super) fn prepare(
    story: &mut Story,
    size: [u32; 2],
    load: &mut impl FnMut(&str) -> Result<Vec<u8>>,
) -> Result<()> {
    ensure!(story.media.len() <= 32, "maximum 32 media definitions");
    let mut library = BTreeMap::new();
    for (i, c) in story.media.iter().enumerate() {
        c.validate().with_context(|| format!("media[{i}]"))?;
        ensure!(
            library.insert(c.id.as_str(), c).is_none(),
            "duplicate media id {}",
            c.id
        );
    }
    // Share one prepared clip across uses. Shorter spans read a prefix.
    let mut spans = BTreeMap::<&str, u64>::new();
    for scene in &story.scenes {
        for l in scene.layers.iter().filter(|l| l.kind == "media") {
            let id = l.asset.as_deref().context("media needs asset")?;
            let clip = library
                .get(id)
                .with_context(|| format!("unknown media {id}"))?;
            let len = span(l, scene.duration)?;
            let longest = spans.entry(&clip.id).or_default();
            *longest = (*longest).max(len);
        }
    }
    let mut originals = Assets::new();
    let mut prepared = BTreeMap::new();
    let mut input_bytes = 0;
    let mut output_bytes = 0;
    for (id, len) in spans {
        let c = library[id];
        let Some(alias) = &c.video else { continue };
        if !originals.contains_key(alias) {
            let bytes = load(alias).with_context(|| format!("missing video {alias}"))?;
            input_bytes += bytes.len();
            ensure!(
                input_bytes <= 128 * 1024 * 1024,
                "source video budget exceeded"
            );
            originals.insert(alias.clone(), bytes);
        }
        let (dims, bytes) = c
            .retime(&originals[alias], len)
            .with_context(|| format!("media {id}"))?;
        let key = format!("Video_{}", &aiv_container::hash(&bytes)[..32]);
        if !story.generated.contains_key(&key) {
            output_bytes += bytes.len();
            ensure!(
                output_bytes <= 128 * 1024 * 1024,
                "prepared video budget exceeded"
            );
            story.generated.insert(key.clone(), bytes);
        }
        prepared.insert(id, (key, dims[0] as f64 / dims[1] as f64));
    }
    let mut budget = 0;
    for scene in &mut story.scenes {
        for l in scene.layers.iter_mut().filter(|l| l.kind == "media") {
            ensure!(
                l.color.is_none() && l.gradient.is_none() && l.delay.is_none(),
                "media uses its own colors and does not support copy delay"
            );
            let id = l.asset.as_deref().context("media needs asset")?;
            let c = library[id];
            if let Some((alias, aspect)) = prepared.get(id) {
                l.kind = "image".into();
                l.asset = Some(alias.clone());
                place(l, size.map(f64::from), *aspect)?;
            } else {
                place(l, size.map(f64::from), 1.)?;
                c.sequence(l, span(l, scene.duration)?, &mut budget)?;
            }
        }
    }
    Ok(())
}
