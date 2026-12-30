use super::*;

pub(super) struct Matte {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
    pub alpha: Vec<u8>,
}
impl Matte {
    pub fn at(&self, x: u32, y: u32) -> u8 {
        if x < self.x || y < self.y || x >= self.x + self.w || y >= self.y + self.h {
            return 0;
        }
        self.alpha[((y - self.y) * self.w + x - self.x) as usize]
    }
}
pub(super) fn blend(dst: &mut [u8], src: &[u8], opacity: f32, mode: Option<&str>) {
    let Some(mode) = mode.filter(|v| *v != "normal") else {
        return over(dst, src, opacity);
    };
    if src[3] == 0 {
        return;
    }
    let alpha = opacity * src[3] as f32 / 255.;
    for i in 0..3 {
        let a = linear(dst[i] as f32 / 255.);
        let b = linear(src[i] as f32 / src[3] as f32);
        let c = match mode {
            "multiply" => a * b,
            "screen" => a + b - a * b,
            "overlay" if a < 0.5 => 2. * a * b,
            "overlay" => 1. - 2. * (1. - a) * (1. - b),
            "difference" => (a - b).abs(),
            "add" => (a + b).min(1.),
            _ => b,
        };
        dst[i] = srgb(a + alpha * (c - a));
    }
}

pub(super) fn grade(out: &mut Pixmap, g: &Grade, margin: [u32; 2], frame: u32) {
    let [x0, y0] = margin;
    let (w, h) = (out.width(), out.height());
    let (gain, lift, sat, contrast) = match g.filter.as_deref() {
        Some("noir") => ([1.; 3], [0.; 3], 0., 1.22),
        Some("sunset") => ([1.14, 0.96, 0.78], [5., 1., 0.], 1.08, 1.03),
        Some("teal") => ([1.06, 1., 0.98], [-9., 8., 14.], 1.09, 1.1),
        Some("vintage") => ([1., 0.94, 0.84], [11., 7., 6.], 0.68, 0.91),
        _ => ([1.; 3], [0.; 3], 1., 1.),
    };
    let sat = sat * g.saturation.unwrap_or(1.) as f32;
    let contrast = contrast * g.contrast.unwrap_or(1.) as f32;
    let exposure = (g.exposure as f32).exp2();
    let lut: [f32; 256] =
        std::array::from_fn(|j| srgb((linear(j as f32 / 255.) * exposure).min(1.)) as f32);
    for y in y0..h - y0 {
        let ny = (2. * y as f32 + 1. - h as f32) / (h - 2 * y0) as f32;
        for x in x0..w - x0 {
            let nx = (2. * x as f32 + 1. - w as f32) / (w - 2 * x0) as f32;
            let shade = 1. - g.vignette as f32 * ((nx * nx + ny * ny) * 0.5).powi(2);
            let mut s = (y * w + x) ^ frame.wrapping_mul(1664525);
            s = (s ^ (s >> 16)).wrapping_mul(0x7feb352d);
            s = (s ^ (s >> 15)).wrapping_mul(0x846ca68b);
            let noise = ((s >> 24) as f32 - 127.5) * 0.24 * g.grain as f32;
            let start = ((y * w + x) * 4) as usize;
            let d = &mut out.data_mut()[start..start + 3];
            let c = [d[0], d[1], d[2]].map(|v| lut[v as usize]);
            let gray = c[0] * 0.2126 + c[1] * 0.7152 + c[2] * 0.0722;
            for i in 0..3 {
                let v = gray + (c[i] - gray) * sat;
                let value = ((v - 127.5) * contrast + 127.5) * gain[i] + lift[i];
                d[i] = (value * shade + noise).round() as u8;
            }
        }
    }
}

// Shape whole lines first, then animate clusters in visual order.
// The complete outline determines the anchor even during the reveal.
pub(super) fn styled(
    font: &[u8],
    value: &str,
    size: f32,
    style: &Typography,
    progress: f32,
) -> Result<Option<Path>> {
    let face = Face::from_slice(font, 0).context("invalid font")?;
    let scale = size / face.units_per_em() as f32;
    let runs = value
        .split('\n')
        .map(|line| {
            let mut buf = UnicodeBuffer::new();
            buf.push_str(line);
            buf.guess_segment_properties();
            rustybuzz::shape(&face, &[], buf)
        })
        .collect::<Vec<_>>();
    let clusters = |r: &rustybuzz::GlyphBuffer| {
        r.glyph_infos()
            .windows(2)
            .filter(|p| p[0].cluster != p[1].cluster)
            .count()
            + usize::from(!r.is_empty())
    };
    let count = runs.iter().map(clusters).sum::<usize>().max(1) as f32;
    let mut full = Pen(PathBuilder::new(), 0., 0.);
    let mut active = Pen(PathBuilder::new(), 0., 0.);
    let mut index = 0.;
    for (line, r) in runs.iter().enumerate() {
        let tracking = style.tracking as f32 / scale;
        let width = r
            .glyph_positions()
            .iter()
            .map(|p| p.x_advance as f32)
            .sum::<f32>()
            + clusters(r).saturating_sub(1) as f32 * tracking;
        let mut x = match style.align.as_deref() {
            Some("left") => 0.,
            Some("right") => -width,
            _ => -width / 2.,
        };
        let baseline = line as f32 * style.leading.unwrap_or(1.15) as f32 * size / scale;
        let mut prev = None;
        for (g, p) in r.glyph_infos().iter().zip(r.glyph_positions()) {
            if prev != Some(g.cluster) {
                if prev.is_some() {
                    x += tracking;
                }
                prev = Some(g.cluster);
                index += 1.;
            }
            full.1 = x + p.x_offset as f32;
            full.2 = baseline - p.y_offset as f32;
            let id = GlyphId(g.glyph_id as u16);
            face.outline_glyph(id, &mut full);
            let u = progress * (count + 3.) - index + 1.;
            let (show, dy) = match style.reveal.as_deref() {
                Some("typewriter") => (progress * count > index - 1., 0.),
                Some("rise") => (u > 0., (1. - u / 4.).max(0.).powi(2) * 0.65),
                Some("wave") => (
                    true,
                    -0.3 * (std::f32::consts::PI * (u / 4.).clamp(0., 1.)).sin(),
                ),
                _ => (true, 0.),
            };
            if show {
                active.1 = full.1;
                active.2 = full.2 + dy * size / scale;
                face.outline_glyph(id, &mut active);
            }
            x += p.x_advance as f32;
        }
    }
    let Some(all) = full.0.finish() else {
        return Ok(None);
    };
    let shear = if style.italic { -0.2 } else { 0. };
    let b = all.bounds();
    let y = (b.top() + b.bottom()) / 2.;
    let x = (b.left() + b.right()) / 2.;
    Ok(active.0.finish().and_then(|p| {
        p.transform(Transform::from_row(
            scale,
            0.,
            shear * scale,
            scale,
            -(x + shear * y) * scale,
            -y * scale,
        ))
    }))
}
