mod cam3d;
mod composite;
mod fx;
mod mesh3d;
pub mod sheet;
use aiv_assets::Assets;
use aiv_ir::*;
use anyhow::{Context, Result, ensure};
use rustybuzz::{
    Face, UnicodeBuffer,
    ttf_parser::{GlyphId, OutlineBuilder},
};
use tiny_skia::*;
fn silhouette(form: &str, w: f32, h: f32) -> Result<Path> {
    let (x, y) = (w / 2., h / 2.);
    let bounds = Rect::from_xywh(-x, -y, w, h).context("invalid size")?;
    let mut p = PathBuilder::new();
    match form {
        "rect" => return Ok(PathBuilder::from_rect(bounds)),
        "ellipse" => p.push_oval(bounds),
        "pill" => {
            let r = x.min(y);
            let k = 0.5522848 * r;
            p.move_to(-x + r, -y);
            p.line_to(x - r, -y);
            p.cubic_to(x - r + k, -y, x, -y + r - k, x, -y + r);
            p.line_to(x, y - r);
            p.cubic_to(x, y - r + k, x - r + k, y, x - r, y);
            p.line_to(-x + r, y);
            p.cubic_to(-x + r - k, y, -x, y - r + k, -x, y - r);
            p.line_to(-x, -y + r);
            p.cubic_to(-x, -y + r - k, -x + r - k, -y, -x + r, -y);
        }
        "triangle" => {
            p.move_to(0., -y);
            p.line_to(x, y);
            p.line_to(-x, y);
        }
        "diamond" | "hexagon" | "star" => {
            let count = match form {
                "diamond" => 4,
                "hexagon" => 6,
                _ => 10,
            };
            p.move_to(0., -y);
            for i in 1..count {
                let theta = std::f32::consts::TAU * i as f32 / count as f32;
                let r = if count == 10 && i % 2 == 1 { 0.45 } else { 1. };
                p.line_to(x * r * theta.sin(), -y * r * theta.cos());
            }
        }
        _ => anyhow::bail!("unknown form"),
    }
    p.close();
    p.finish().context("invalid silhouette")
}

struct Pen(PathBuilder, f32, f32);
impl OutlineBuilder for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to(x + self.1, self.2 - y)
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to(x + self.1, self.2 - y)
    }
    fn quad_to(&mut self, x: f32, y: f32, a: f32, b: f32) {
        self.0
            .quad_to(x + self.1, self.2 - y, a + self.1, self.2 - b)
    }
    fn curve_to(&mut self, x: f32, y: f32, a: f32, b: f32, u: f32, v: f32) {
        self.0.cubic_to(
            x + self.1,
            self.2 - y,
            a + self.1,
            self.2 - b,
            u + self.1,
            self.2 - v,
        )
    }
    fn close(&mut self) {
        self.0.close()
    }
}
fn text(font: &[u8], s: &str, size: f32) -> Result<Option<Path>> {
    let f = Face::from_slice(font, 0).context("invalid font")?;
    let mut buf = UnicodeBuffer::new();
    buf.push_str(s);
    buf.guess_segment_properties();
    let run = rustybuzz::shape(&f, &[], buf);
    let mut pen = Pen(PathBuilder::new(), 0., 0.);
    let mut advance = 0.;
    for (g, p) in run.glyph_infos().iter().zip(run.glyph_positions()) {
        pen.1 = advance + p.x_offset as f32;
        pen.2 = -(p.y_offset as f32);
        f.outline_glyph(GlyphId(g.glyph_id as u16), &mut pen);
        advance += p.x_advance as f32;
    }
    let scale = size / f.units_per_em() as f32;
    Ok(pen.0.finish().and_then(|p| {
        let b = p.bounds();
        p.transform(Transform::from_row(
            scale,
            0.,
            0.,
            scale,
            -(b.left() + b.right()) * scale / 2.,
            -(b.top() + b.bottom()) * scale / 2.,
        ))
    }))
}
fn rgb(c: u32) -> [u8; 3] {
    [(c >> 16) as u8, (c >> 8) as u8, c as u8]
}
use std::sync::{Arc, OnceLock};

fn srgb_to_lin_exact(x: f32) -> f32 {
    if x <= 0.04045 {
        x / 12.92
    } else {
        ((x + 0.055) / 1.055).powf(2.4)
    }
}

fn srgb_u8_lut() -> &'static [f32; 256] {
    static LUT: OnceLock<[f32; 256]> = OnceLock::new();
    LUT.get_or_init(|| std::array::from_fn(|i| srgb_to_lin_exact(i as f32 / 255.0)))
}

fn srgb_f32_lut() -> &'static [f32; 1025] {
    static LUT: OnceLock<[f32; 1025]> = OnceLock::new();
    LUT.get_or_init(|| std::array::from_fn(|i| srgb_to_lin_exact(i as f32 / 1024.0)))
}

fn lin_to_srgb_lut() -> &'static [u8; 16385] {
    static LUT: OnceLock<[u8; 16385]> = OnceLock::new();
    LUT.get_or_init(|| {
        std::array::from_fn(|i| {
            let x = i as f32 / 16384.0;
            let v = if x <= 0.0031308 {
                x * 12.92
            } else {
                1.055 * x.powf(1.0 / 2.4) - 0.055
            };
            (v * 255.0).round().clamp(0.0, 255.0) as u8
        })
    })
}

#[inline]
pub(crate) fn linear_u8(v: u8) -> f32 {
    srgb_u8_lut()[v as usize]
}

#[inline]
pub(crate) fn linear(x: f32) -> f32 {
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }
    if x <= 0.04045 {
        return x * (1.0 / 12.92);
    }
    let lut = srgb_f32_lut();
    let pos = x * 1024.0;
    let idx = pos as usize;
    let frac = pos - idx as f32;
    let a = lut[idx];
    a + (lut[idx + 1] - a) * frac
}

#[inline]
pub(crate) fn srgb(x: f32) -> u8 {
    if x <= 0.0 {
        return 0;
    }
    if x >= 1.0 {
        return 255;
    }
    if x <= 0.0031308 {
        return (x * (12.92 * 255.0)).round() as u8;
    }
    lin_to_srgb_lut()[(x * 16384.0 + 0.5) as usize]
}

fn over(dst: &mut [u8], src: &[u8], opacity: f32) {
    match src[3] {
        0 => (),
        255 if opacity == 1. => dst[..3].copy_from_slice(&src[..3]),
        alpha => {
            let a = opacity * alpha as f32 / 255.;
            let inv_a = 1.0 - a;
            let inv_alpha = 1.0 / alpha as f32;
            for i in 0..3 {
                dst[i] = srgb(a * linear(src[i] as f32 * inv_alpha) + inv_a * linear_u8(dst[i]))
            }
        }
    }
}
const MAX_CACHE_BYTES: usize = 128 * 1024 * 1024;
const MAX_VIDEO_BYTES: usize = 64 * 1024 * 1024;
const MAX_VIDEO_FRAMES: usize = 16;
const MAX_CEL_BYTES: usize = 64 * 1024 * 1024;
const MAX_CEL_FRAMES: usize = 32;
const MAX_SVG_ENTRIES: usize = 128;
const MAX_TEXT_ENTRIES: usize = 256;

type AssetKey = (String, usize, u64, u64);
type StyleKey = (u64, u64, Option<String>, bool);
type TextKey = (AssetKey, String, u32, Option<StyleKey>);

fn hash_slice(bytes: &[u8], h1: &mut u64, h2: &mut u64) {
    let mut chunks = bytes.chunks_exact(8);
    for chunk in &mut chunks {
        let word = u64::from_le_bytes(chunk.try_into().unwrap());
        *h1 ^= word;
        *h1 = h1.wrapping_mul(0x0000_0100_0000_01b3);
        *h2 = h2.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ word;
        *h2 = h2.rotate_left(13);
    }
    for &b in chunks.remainder() {
        *h1 ^= u64::from(b);
        *h1 = h1.wrapping_mul(0x0000_0100_0000_01b3);
        *h2 = h2.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ u64::from(b);
        *h2 = h2.rotate_left(13);
    }
}

fn asset_key(alias: &str, bytes: &[u8]) -> AssetKey {
    let mut h1 = 0xcbf2_9ce4_8422_2325u64 ^ (bytes.len() as u64);
    let mut h2 = 0x8422_2325_cbf2_9ce4u64.wrapping_add(bytes.len() as u64);
    if bytes.len() <= 4096 {
        hash_slice(bytes, &mut h1, &mut h2);
    } else {
        // O(1) deterministic 4 KiB content fingerprint (32 evenly-spaced 128-byte windows)
        // avoids re-hashing multi-megabyte .aivcel/.aivmj payloads on every frame.
        const WINDOWS: usize = 32;
        const WIN_LEN: usize = 128;
        let span = bytes.len() - WIN_LEN;
        for w in 0..WINDOWS {
            let off = (span * w) / (WINDOWS - 1);
            hash_slice(&bytes[off..off + WIN_LEN], &mut h1, &mut h2);
        }
    }
    (alias.to_owned(), bytes.len(), h1, h2)
}

fn movie_fingerprint(m: &Movie) -> u64 {
    let mut h1 = 0xcbf2_9ce4_8422_2325u64 ^ m.duration;
    let mut h2 = 0x8422_2325_cbf2_9ce4u64 ^ (m.scenes.len() as u64);
    hash_slice(m.title.as_bytes(), &mut h1, &mut h2);
    for s in &m.scenes {
        hash_slice(s.id.as_bytes(), &mut h1, &mut h2);
        h1 ^= s.start ^ s.end ^ (s.nodes.len() as u64);
    }
    h1 ^ h2.rotate_left(17)
}

/// Bounded cross-frame cache for decoded raster images, parsed SVG trees,
/// decoded video and cel frames, 3D meshes, frozen transition frames, and statically shaped text paths.
#[derive(Default)]
pub struct Cache {
    pngs: std::collections::HashMap<AssetKey, Pixmap>,
    svgs: std::collections::HashMap<AssetKey, aiv_assets::SvgTree>,
    videos: std::collections::HashMap<(AssetKey, u64), Pixmap>,
    cels: std::collections::HashMap<(AssetKey, usize), Pixmap>,
    meshes: std::collections::HashMap<AssetKey, Arc<aiv_assets::mesh::MeshData>>,
    texts: std::collections::HashMap<TextKey, Option<Path>>,
    transition_prev: Option<(u64, u64, [u32; 2], Pixmap)>,
    png_bytes: usize,
    video_bytes: usize,
    cel_bytes: usize,
}

impl Cache {
    pub fn clear(&mut self) {
        self.pngs.clear();
        self.svgs.clear();
        self.videos.clear();
        self.cels.clear();
        self.meshes.clear();
        self.texts.clear();
        self.transition_prev = None;
        self.png_bytes = 0;
        self.video_bytes = 0;
        self.cel_bytes = 0;
    }

    pub fn len(&self) -> usize {
        self.pngs.len()
            + self.svgs.len()
            + self.videos.len()
            + self.cels.len()
            + self.meshes.len()
            + self.texts.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn mesh(&mut self, alias: &str, bytes: &[u8]) -> Result<Arc<aiv_assets::mesh::MeshData>> {
        let key = asset_key(alias, bytes);
        if !self.meshes.contains_key(&key) {
            let decoded = Arc::new(aiv_assets::mesh::decode(bytes)?);
            if self.meshes.len() >= 64 {
                self.meshes.clear();
            }
            self.meshes.insert(key.clone(), decoded);
        }
        Ok(Arc::clone(&self.meshes[&key]))
    }

    fn png(&mut self, alias: &str, bytes: &[u8]) -> Result<&Pixmap> {
        let key = asset_key(alias, bytes);
        if !self.pngs.contains_key(&key) {
            aiv_assets::image_size(bytes)?;
            let img = Pixmap::decode_png(bytes)?;
            let cost = img.data().len();
            if self.png_bytes.saturating_add(cost) > MAX_CACHE_BYTES {
                self.pngs.clear();
                self.png_bytes = 0;
            }
            self.png_bytes = self.png_bytes.saturating_add(cost);
            self.pngs.insert(key.clone(), img);
        }
        Ok(&self.pngs[&key])
    }

    fn svg(&mut self, alias: &str, bytes: &[u8]) -> Result<&aiv_assets::SvgTree> {
        let key = asset_key(alias, bytes);
        if !self.svgs.contains_key(&key) {
            let tree = aiv_assets::svg(bytes)?;
            if self.svgs.len() >= MAX_SVG_ENTRIES {
                self.svgs.clear();
            }
            self.svgs.insert(key.clone(), tree);
        }
        Ok(&self.svgs[&key])
    }

    fn video(&mut self, alias: &str, bytes: &[u8], video_tick: u64) -> Result<&Pixmap> {
        let key = (asset_key(alias, bytes), video_tick / 1600);
        if !self.videos.contains_key(&key) {
            let img = aiv_assets::footage::frame(bytes, video_tick)?;
            let cost = img.data().len();
            if self.videos.len() >= MAX_VIDEO_FRAMES
                || self.video_bytes.saturating_add(cost) > MAX_VIDEO_BYTES
            {
                self.videos.clear();
                self.video_bytes = 0;
            }
            self.video_bytes = self.video_bytes.saturating_add(cost);
            self.videos.insert(key.clone(), img);
        }
        Ok(&self.videos[&key])
    }

    fn cel(&mut self, alias: &str, bytes: &[u8], cel_tick: u64) -> Result<&Pixmap> {
        let idx = aiv_assets::cel::frame_index(bytes, cel_tick)?;
        let key = (asset_key(alias, bytes), idx);
        if !self.cels.contains_key(&key) {
            let img = aiv_assets::cel::frame_by_index(bytes, idx)?;
            let cost = img.data().len();
            if self.cels.len() >= MAX_CEL_FRAMES
                || self.cel_bytes.saturating_add(cost) > MAX_CEL_BYTES
            {
                self.cels.clear();
                self.cel_bytes = 0;
            }
            self.cel_bytes = self.cel_bytes.saturating_add(cost);
            self.cels.insert(key.clone(), img);
        }
        Ok(&self.cels[&key])
    }

    fn text_path(
        &mut self,
        font_alias: &str,
        font: &[u8],
        value: &str,
        size: f32,
        style: Option<&Typography>,
    ) -> Result<Option<Path>> {
        let style_key = style.map(|s| {
            (
                s.tracking.to_bits(),
                s.leading.unwrap_or(1.15).to_bits(),
                s.align.clone(),
                s.bold,
            )
        });
        let key = (
            asset_key(font_alias, font),
            value.to_owned(),
            size.to_bits(),
            style_key,
        );
        if let Some(cached) = self.texts.get(&key) {
            return Ok(cached.clone());
        }
        let path = if let Some(s) = style {
            composite::styled(font, value, size, s, 1.)?
        } else {
            text(font, value, size)?
        };
        if self.texts.len() >= MAX_TEXT_ENTRIES {
            self.texts.clear();
        }
        self.texts.insert(key, path.clone());
        Ok(path)
    }
}

/// All frames are evaluated independently. Rasterize only the visible object bounds.
pub fn render(m: &Movie, assets: &Assets, t: f64, size: [u32; 2]) -> Result<Pixmap> {
    let mut cache = Cache::default();
    render_cached(m, assets, t, size, &mut cache)
}

/// Render a frame while reusing decoded PNGs and parsed SVG trees across frames.
pub fn render_cached(
    m: &Movie,
    assets: &Assets,
    t: f64,
    size: [u32; 2],
    cache: &mut Cache,
) -> Result<Pixmap> {
    let mut current = render_at(m, assets, t, size, cache)?;
    if let Some(scene) = m.scene_at(t)
        && let Some(tr) = &scene.transition
        && scene.start > 0
        && t < (scene.start + tr.duration) as f64
    {
        let fp = movie_fingerprint(m);
        let hit = cache
            .transition_prev
            .as_ref()
            .is_some_and(|(cfp, cstart, csize, _)| {
                *cfp == fp && *cstart == scene.start && *csize == size
            });
        if !hit {
            let prev = render_at(m, assets, (scene.start - 1) as f64, size, cache)?;
            cache.transition_prev = Some((fp, scene.start, size, prev));
        }
        let previous = &cache.transition_prev.as_ref().unwrap().3;
        let u = ((t - scene.start as f64) / tr.duration as f64).clamp(0., 1.) as f32;
        let width = size[0] as usize;
        if tr.kind == "slide" {
            let margin = (((size[0] as f32 - size[1] as f32 * m.size[0] as f32 / m.size[1] as f32)
                * 0.5)
                .max(0.)
                .round() as usize)
                .min(width / 2);
            let span = width.saturating_sub(2 * margin);
            if span == 0 {
                return Ok(current);
            }
            let shift = ((span as f32 * (1. - u)).round() as usize).min(span);
            for (row, old) in current
                .pixels_mut()
                .chunks_exact_mut(width)
                .zip(previous.pixels().chunks_exact(width))
            {
                row.copy_within(margin..margin + span - shift, margin + shift);
                row[margin..margin + shift]
                    .copy_from_slice(&old[margin + span - shift..margin + span]);
            }
            return Ok(current);
        }
        let radius2 = (size[0].pow(2) + size[1].pow(2)) as f32 * u * u;
        for (i, (dest, src)) in current
            .data_mut()
            .chunks_exact_mut(4)
            .zip(previous.data().chunks_exact(4))
            .enumerate()
        {
            let x = (i % width) as f32;
            let y = (i / width) as f32;
            let hide = match tr.kind.as_str() {
                "wipe" => x >= u * size[0] as f32,
                "blinds" => ((y + 0.5) * 8. / size[1] as f32).fract() >= u,
                "iris" => {
                    (2. * x + 1. - size[0] as f32).powi(2) + (2. * y + 1. - size[1] as f32).powi(2)
                        >= radius2
                }
                "fade" => {
                    if u < 0.5 {
                        dest.copy_from_slice(src);
                    }
                    over(dest, &[0, 0, 0, 255], 1. - (2. * u - 1.).abs());
                    false
                }
                _ => {
                    over(dest, src, 1. - u);
                    false
                }
            };
            if hide {
                dest.copy_from_slice(src);
            }
        }
    }
    Ok(current)
}
struct RenderCtx<'a> {
    movie: &'a Movie,
    scene: &'a Scene,
    assets: &'a Assets,
    poses: Vec<Pose>,
    owners: Vec<Option<usize>>,
    sources: std::collections::BTreeSet<&'a str>,
    local_tick: f64,
    scale: f32,
    dx: f32,
    dy: f32,
    canvas: [u32; 2],
    margin: [u32; 2],
    cam3d: Option<cam3d::Camera3DView>,
}

struct RenderState<'a> {
    cache: &'a mut Cache,
    masks: std::collections::BTreeMap<&'a str, composite::Matte>,
    mask_bytes: u64,
    work: u64,
}

const FRAME_WORK_BUDGET: u64 = 256 * 1024 * 1024;

fn eval_track_blur(n: &Node, pose: Pose, local_tick: f64, fps: [u32; 2]) -> f64 {
    let Some(track) = n.tracks.get("blur") else {
        return 0.0;
    };
    let eval_t = if pose.step_frames > 1 && fps[0] > 0 && fps[1] > 0 {
        let step_ticks =
            48000.0 * f64::from(fps[1]) * f64::from(pose.step_frames) / f64::from(fps[0]);
        if step_ticks.is_finite() && step_ticks > 0.0 {
            ((local_tick / step_ticks).floor() * step_ticks).max(0.0)
        } else {
            local_tick
        }
    } else {
        local_tick
    };
    track.at(eval_t).clamp(0.0, 64.0)
}

fn clip_rect(ctx: &RenderCtx, clip: Option<[f64; 4]>) -> [u32; 4] {
    let [w, h] = ctx.canvas;
    if let Some([a, b, cw, ch]) = clip {
        [
            (ctx.dx + a as f32 * ctx.scale).round().max(0.) as u32,
            (ctx.dy + b as f32 * ctx.scale).round().max(0.) as u32,
            (ctx.dx + (a + cw) as f32 * ctx.scale).round().max(0.) as u32,
            (ctx.dy + (b + ch) as f32 * ctx.scale).round().max(0.) as u32,
        ]
    } else {
        [0, 0, w, h]
    }
}

fn node_world_transform(ctx: &RenderCtx, n: &Node, pose: Pose, offset: [f32; 2]) -> Transform {
    let [px, py] = pose.map(n.pivot.unwrap_or_default().map(|v| -v));
    let x = ctx.dx + px as f32 * ctx.scale + offset[0];
    let y = ctx.dy + py as f32 * ctx.scale + offset[1];
    let [m00, m01, m10, m11] = pose.matrix.map(|v| v as f32 * ctx.scale);
    Transform::from_row(m00, m10, m01, m11, x, y)
}

fn leaf_shape_bounds(
    ctx: &RenderCtx,
    state: &mut RenderState,
    n: &Node,
) -> Result<Option<(Rect, f32)>> {
    let source_tick = n.span.as_ref().map_or(ctx.local_tick, |s| {
        ctx.local_tick - s.start as f64 + s.offset as f64
    });
    let path = match &n.shape {
        Shape::Group {} => return Ok(None),
        Shape::Circle(radius) => {
            PathBuilder::from_circle(0., 0., *radius as f32).context("circle")?
        }
        Shape::Text { value, size, font } => {
            let font_bytes = ctx.assets.get(font).context("missing font")?;
            let layout = if let Some(style) = &n.typography {
                if style.reveal.is_none() {
                    state
                        .cache
                        .text_path(font, font_bytes, value, *size as f32, Some(style))?
                } else {
                    let len = n
                        .span
                        .as_ref()
                        .map_or(ctx.scene.end - ctx.scene.start, |s| s.end - s.start)
                        as f64;
                    let duration = style.seconds.map_or(len.min(48000.), |s| s * 48000.);
                    composite::styled(
                        font_bytes,
                        value,
                        *size as f32,
                        style,
                        (source_tick / duration).clamp(0., 1.) as f32,
                    )?
                }
            } else {
                state
                    .cache
                    .text_path(font, font_bytes, value, *size as f32, None)?
            };
            let Some(p) = layout else {
                return Ok(None);
            };
            p
        }
        Shape::Image { size, .. } | Shape::Mesh { size, .. } | Shape::Rect(size) => {
            let [a, b] = size.map(|x| x as f32);
            silhouette(n.form.as_deref().unwrap_or("rect"), a, b)?
        }
    };
    let bold = match n.shape {
        Shape::Text { size, .. } if n.typography.as_ref().is_some_and(|s| s.bold) => {
            size as f32 * 0.045
        }
        _ => 0.,
    };
    Ok(Some((path.bounds(), bold)))
}

/// Compute tight canvas pixel bounds `[l, t, r, b]` for a composite group's descendants.
fn composite_bounds(
    ctx: &RenderCtx,
    state: &mut RenderState,
    group_idx: usize,
) -> Result<Option<[u32; 4]>> {
    let [w, h] = ctx.canvas;
    let [x0, y0] = ctx.margin;
    let mut min_l = w;
    let mut min_t = h;
    let mut max_r = 0u32;
    let mut max_b = 0u32;
    let mut any = false;

    for (idx, n) in ctx.scene.nodes.iter().enumerate() {
        if ctx.owners[idx] != Some(group_idx) {
            continue;
        }
        let pose = ctx.poses[idx];
        if pose.local_opacity == 0. || pose.opacity == 0. || pose.effective_scale() < 1e-6 {
            continue;
        }
        let project_rect_3d = |cam: &cam3d::Camera3DView, r: Rect, pad: f32| -> Option<[u32; 4]> {
            let [piv_x, piv_y] = n.pivot.unwrap_or_default();
            let corners = [
                [f64::from(r.left()) - piv_x, f64::from(r.top()) - piv_y],
                [f64::from(r.right()) - piv_x, f64::from(r.top()) - piv_y],
                [f64::from(r.right()) - piv_x, f64::from(r.bottom()) - piv_y],
                [f64::from(r.left()) - piv_x, f64::from(r.bottom()) - piv_y],
            ];
            let mut l = f64::INFINITY;
            let mut t = f64::INFINITY;
            let mut rr = f64::NEG_INFINITY;
            let mut bb = f64::NEG_INFINITY;
            let mut ok = false;
            for c in corners {
                let wp = cam.node_local_to_world(&pose, c);
                if let Some((scr, _)) = cam.project_world(wp) {
                    l = l.min(scr[0]);
                    t = t.min(scr[1]);
                    rr = rr.max(scr[0]);
                    bb = bb.max(scr[1]);
                    ok = true;
                }
            }
            if !ok {
                return None;
            }
            let p = f64::from(pad);
            Some([
                ((l - p).floor().max(0.0) as u32).max(x0),
                ((t - p).floor().max(0.0) as u32).max(y0),
                ((rr + p).ceil().max(0.0) as u32).min(w - x0),
                ((bb + p).ceil().max(0.0) as u32).min(h - y0),
            ])
        };
        let child_rect = if matches!(n.shape, Shape::Group {}) {
            if n.composite {
                composite_bounds(ctx, state, idx)?
            } else {
                None
            }
        } else if n.form.as_deref() == Some("light")
            && let Shape::Rect(size) = n.shape
        {
            let [a, b] = size.map(|v| v as f32 * 0.5);
            if let Some(cam) = ctx
                .cam3d
                .filter(|_| ctx.scene.camera3d.is_some() || pose.has_3d())
            {
                Rect::from_xywh(-a, -b, 2. * a, 2. * b).and_then(|r| project_rect_3d(&cam, r, 0.0))
            } else {
                let world = node_world_transform(ctx, n, pose, [0., 0.]);
                Rect::from_xywh(-a, -b, 2. * a, 2. * b)
                    .and_then(|r| r.transform(world))
                    .map(|bounds| {
                        [
                            (bounds.left().floor() as u32).max(x0),
                            (bounds.top().floor() as u32).max(y0),
                            (bounds.right().ceil() as u32).min(w - x0),
                            (bounds.bottom().ceil() as u32).min(h - y0),
                        ]
                    })
            }
        } else if let Some((b, bold)) = leaf_shape_bounds(ctx, state, n)? {
            let blur_val = eval_track_blur(n, pose, ctx.local_tick, ctx.movie.fps);
            let fx_pad = fx::extra_padding(n.fx.as_ref(), blur_val, ctx.scale);
            let sh_pad = n.shadow.as_ref().map_or(0., |s| {
                let off = s.offset[0].abs().max(s.offset[1].abs()) as f32 * ctx.scale;
                let bl = (s.blur as f32 * ctx.scale).min(256.);
                off + bl
            });
            let zoom = ctx.scale * pose.effective_scale() as f32;
            let pad = fx_pad.max(sh_pad) + bold * zoom;
            if let Some(cam) = ctx.cam3d.filter(|_| {
                ctx.scene.camera3d.is_some()
                    || pose.has_3d()
                    || matches!(n.shape, Shape::Mesh { .. })
            }) {
                project_rect_3d(&cam, b, pad)
            } else {
                let world = node_world_transform(ctx, n, pose, [0., 0.]);
                let bounds = b.transform(world).context("invalid transform")?;
                Some([
                    ((bounds.left() - pad).floor() as u32).max(x0),
                    ((bounds.top() - pad).floor() as u32).max(y0),
                    ((bounds.right() + pad).ceil() as u32).min(w - x0),
                    ((bounds.bottom() + pad).ceil() as u32).min(h - y0),
                ])
            }
        } else {
            None
        };
        if let Some([l, t, r, b]) = child_rect
            && r > l
            && b > t
        {
            min_l = min_l.min(l);
            min_t = min_t.min(t);
            max_r = max_r.max(r);
            max_b = max_b.max(b);
            any = true;
        }
    }
    if !any {
        return Ok(None);
    }
    let group_node = &ctx.scene.nodes[group_idx];
    let group_pose = ctx.poses[group_idx];
    let blur_val = eval_track_blur(group_node, group_pose, ctx.local_tick, ctx.movie.fps);
    let pad = fx::extra_padding(group_node.fx.as_ref(), blur_val, ctx.scale).ceil() as u32;
    let l = min_l.saturating_sub(pad).max(x0);
    let t = min_t.saturating_sub(pad).max(y0);
    let r = max_r.saturating_add(pad).min(w - x0);
    let b = max_b.saturating_add(pad).min(h - y0);
    if r <= l || b <= t {
        Ok(None)
    } else {
        Ok(Some([l, t, r, b]))
    }
}

struct CompositeShadow<'a> {
    alpha: &'a [u8],
    rect: [u32; 4], // [ax, ay, aw, ah]
    style: &'a Shadow,
    opacity: f32,
    clip: [u32; 4],
    mask: Option<&'a composite::Matte>,
}

fn composite_shadow_from_alpha(
    sh: &CompositeShadow<'_>,
    ctx: &RenderCtx,
    state: &mut RenderState,
    target: &mut Pixmap,
    origin: [u32; 2],
) -> Result<()> {
    let [ax, ay, aw, ah] = sh.rect;
    let alpha = sh.alpha;
    let style = sh.style;
    let opacity = sh.opacity;
    let clip = sh.clip;
    let mask = sh.mask;
    let [sx, sy] = style.offset.map(|v| (v as f32 * ctx.scale).round() as i32);
    let blur = (style.blur as f32 * ctx.scale).round().min(256.) as u32;
    let pad = blur;
    let pw = aw + 2 * pad;
    let ph = ah + 2 * pad;
    state.work = state.work.saturating_add(u64::from(pw) * u64::from(ph));
    ensure!(state.work <= FRAME_WORK_BUDGET, "frame budget exceeded");
    let mut padded = vec![0u8; (pw * ph) as usize];
    for y in 0..ah {
        let src_row = &alpha[(y * aw) as usize..((y + 1) * aw) as usize];
        let dst_off = ((y + pad) * pw + pad) as usize;
        padded[dst_off..dst_off + aw as usize].copy_from_slice(src_row);
    }
    if blur > 0 {
        let mut scratch = vec![0u8; padded.len()];
        for radius in [blur.div_ceil(2), blur / 2] {
            if radius == 0 {
                continue;
            }
            box_pass(&padded, &mut scratch, pw as usize, radius as usize);
            box_pass(&scratch, &mut padded, ph as usize, radius as usize);
        }
    }
    let [r, g, b] = rgb(style.color);
    let tint = [r, g, b, 255];
    let [x0, y0] = ctx.margin;
    let [cw, ch] = ctx.canvas;
    let [ox, oy] = origin;
    let tw = target.width();
    let th = target.height();
    let min_x = ox.max(x0).max(clip[0]);
    let min_y = oy.max(y0).max(clip[1]);
    let max_x = (ox + tw).min(cw - x0).min(clip[2]);
    let max_y = (oy + th).min(ch - y0).min(clip[3]);
    let base_x = ax as i32 + sx - pad as i32;
    let base_y = ay as i32 + sy - pad as i32;
    for py in 0..ph {
        let cy = base_y + py as i32;
        if cy < min_y as i32 || cy >= max_y as i32 {
            continue;
        }
        let cy_u = cy as u32;
        let ty = (cy_u - oy) as usize;
        let row = &padded[(py * pw) as usize..((py + 1) * pw) as usize];
        for (px, &a_raw) in row.iter().enumerate() {
            if a_raw == 0 {
                continue;
            }
            let cx = base_x + px as i32;
            if cx < min_x as i32 || cx >= max_x as i32 {
                continue;
            }
            let cx_u = cx as u32;
            let a = if let Some(m) = mask {
                ((u16::from(a_raw) * u16::from(m.at(cx_u, cy_u)) + 127) / 255) as u8
            } else {
                a_raw
            };
            if a == 0 {
                continue;
            }
            let tx = (cx_u - ox) as usize;
            let off = 4 * (ty * tw as usize + tx);
            composite::blend(
                &mut target.data_mut()[off..off + 4],
                &tint,
                opacity * style.opacity as f32 * a as f32 / 255.,
                None,
            );
        }
    }
    Ok(())
}

fn render_level<'a>(
    ctx: &RenderCtx<'a>,
    state: &mut RenderState<'a>,
    owner: Option<usize>,
    target: &mut Pixmap,
    origin: [u32; 2],
) -> Result<()> {
    let [w, h] = ctx.canvas;
    let [x0, y0] = ctx.margin;
    let [ox, oy] = origin;
    let tw = target.width();
    let th = target.height();
    let min_x = ox.max(x0);
    let min_y = oy.max(y0);
    let max_x = (ox + tw).min(w - x0);
    let max_y = (oy + th).min(h - y0);

    let mut indices: Vec<usize> = (0..ctx.scene.nodes.len())
        .filter(|&i| ctx.owners[i] == owner)
        .collect();
    if let Some(cam) = ctx.cam3d {
        indices.sort_by_key(|&i| {
            let is_src = ctx.sources.contains(ctx.scene.nodes[i].id.as_str());
            let depth_key = -(cam.node_depth(&ctx.poses[i]) * 100.0).round() as i64;
            (!is_src, depth_key, ctx.scene.nodes[i].layer, i)
        });
    } else if !ctx.sources.is_empty() {
        indices.sort_by_key(|&i| !ctx.sources.contains(ctx.scene.nodes[i].id.as_str()));
    }

    for idx in indices {
        let n = &ctx.scene.nodes[idx];
        let pose = ctx.poses[idx];
        let is_source = ctx.sources.contains(n.id.as_str());
        if let Some(name) = &n.mask
            && !state.masks.contains_key(name.as_str())
        {
            continue;
        }
        let opacity = pose.local_opacity as f32;
        if opacity == 0. || pose.opacity == 0. || pose.effective_scale() < 1e-6 {
            continue;
        }

        // Handle native 3D toon-shaded mesh objects (.aivmesh)
        if let Shape::Mesh { asset, size } = &n.shape {
            let cam = ctx.cam3d.unwrap_or_else(|| {
                cam3d::Camera3DView::new(
                    Camera3D::default().at(ctx.local_tick),
                    ctx.movie.size,
                    ctx.scale,
                    [ctx.dx, ctx.dy],
                )
            });
            let bytes = ctx.assets.get(asset).context("missing mesh asset")?;
            let mesh_data = state.cache.mesh(asset, bytes)?;
            let c_rect = clip_rect(ctx, n.clip);
            let bounds_clip = [
                min_x.max(c_rect[0]),
                min_y.max(c_rect[1]),
                max_x.min(c_rect[2]),
                max_y.min(c_rect[3]),
            ];
            let remaining = FRAME_WORK_BUDGET.saturating_sub(state.work);
            let Some((ml, mt, mut tile)) = mesh3d::render_mesh(
                &mesh_data,
                *size,
                n.pivot.unwrap_or_default(),
                &pose,
                &cam,
                bounds_clip,
                remaining,
            ) else {
                continue;
            };
            let (wi, hi) = (tile.width(), tile.height());
            state.work = state.work.saturating_add(u64::from(wi) * u64::from(hi));
            ensure!(state.work <= FRAME_WORK_BUDGET, "frame budget exceeded");
            let dof = cam.dof_blur(cam.node_depth(&pose));
            let blur_val =
                (eval_track_blur(n, pose, ctx.local_tick, ctx.movie.fps) + dof).min(64.0);
            if n.fx.is_some() || blur_val > 0.0 {
                fx::apply(&mut tile, n.fx.as_ref(), blur_val, ctx.scale);
            }
            if is_source {
                state.mask_bytes = state
                    .mask_bytes
                    .saturating_add(u64::from(wi) * u64::from(hi));
                ensure!(state.mask_bytes <= 32 * 1024 * 1024, "mask budget exceeded");
                let alpha = tile
                    .data()
                    .chunks_exact(4)
                    .map(|v| (v[3] as f32 * opacity).round() as u8)
                    .collect();
                state.masks.insert(
                    &n.id,
                    composite::Matte {
                        x: ml,
                        y: mt,
                        w: wi,
                        h: hi,
                        alpha,
                    },
                );
                continue;
            }
            if let Some(style) = &n.shadow {
                let alpha: Vec<u8> = tile.data().chunks_exact(4).map(|v| v[3]).collect();
                let mask_opt = n
                    .mask
                    .as_deref()
                    .and_then(|name| state.masks.get(name))
                    .map(|m| composite::Matte {
                        x: m.x,
                        y: m.y,
                        w: m.w,
                        h: m.h,
                        alpha: m.alpha.clone(),
                    });
                composite_shadow_from_alpha(
                    &CompositeShadow {
                        alpha: &alpha,
                        rect: [ml, mt, wi, hi],
                        style,
                        opacity,
                        clip: bounds_clip,
                        mask: mask_opt.as_ref(),
                    },
                    ctx,
                    state,
                    target,
                    origin,
                )?;
            }
            let mask_ref = n.mask.as_deref().and_then(|name| state.masks.get(name));
            for (i, row) in tile.data().chunks_exact(wi as usize * 4).enumerate() {
                let cy = mt + i as u32;
                if cy < min_y || cy >= max_y {
                    continue;
                }
                let offset = 4 * (((cy - oy) as usize) * tw as usize + (ml - ox) as usize);
                for (px_i, (d, s)) in target.data_mut()[offset..]
                    .chunks_exact_mut(4)
                    .zip(row.chunks_exact(4))
                    .enumerate()
                {
                    if s[3] == 0 {
                        continue;
                    }
                    let mut spx = [s[0], s[1], s[2], s[3]];
                    if let Some(m) = mask_ref {
                        let ma = u16::from(m.at(ml + px_i as u32, cy));
                        if ma == 0 {
                            continue;
                        }
                        for c in &mut spx {
                            *c = ((u16::from(*c) * ma + 127) / 255) as u8;
                        }
                    }
                    composite::blend(d, &spx, opacity, n.blend.as_deref());
                }
            }
            continue;
        }

        // Handle group nodes (plain vs. offscreen composite pre-comp)
        if matches!(n.shape, Shape::Group {}) {
            if !n.composite {
                continue;
            }
            let Some([bl, bt, br, bb]) = composite_bounds(ctx, state, idx)? else {
                continue;
            };
            let (bw, bh) = (br - bl, bb - bt);
            state.work = state.work.saturating_add(u64::from(bw) * u64::from(bh));
            ensure!(state.work <= FRAME_WORK_BUDGET, "frame budget exceeded");
            let mut buf = Pixmap::new(bw, bh).context("composite buffer")?;
            render_level(ctx, state, Some(idx), &mut buf, [bl, bt])?;
            let blur_val = eval_track_blur(n, pose, ctx.local_tick, ctx.movie.fps);
            if n.fx.is_some() || blur_val > 0.0 {
                fx::apply(&mut buf, n.fx.as_ref(), blur_val, ctx.scale);
            }
            if is_source {
                state.mask_bytes = state
                    .mask_bytes
                    .saturating_add(u64::from(bw) * u64::from(bh));
                ensure!(state.mask_bytes <= 32 * 1024 * 1024, "mask budget exceeded");
                let alpha = buf
                    .data()
                    .chunks_exact(4)
                    .map(|v| (v[3] as f32 * opacity).round() as u8)
                    .collect();
                state.masks.insert(
                    &n.id,
                    composite::Matte {
                        x: bl,
                        y: bt,
                        w: bw,
                        h: bh,
                        alpha,
                    },
                );
                continue;
            }
            let c_rect = clip_rect(ctx, n.clip);
            if let Some(style) = &n.shadow {
                let alpha: Vec<u8> = buf.data().chunks_exact(4).map(|v| v[3]).collect();
                let mask_opt = n
                    .mask
                    .as_deref()
                    .and_then(|name| state.masks.get(name))
                    .map(|m| composite::Matte {
                        x: m.x,
                        y: m.y,
                        w: m.w,
                        h: m.h,
                        alpha: m.alpha.clone(),
                    });
                composite_shadow_from_alpha(
                    &CompositeShadow {
                        alpha: &alpha,
                        rect: [bl, bt, bw, bh],
                        style,
                        opacity,
                        clip: c_rect,
                        mask: mask_opt.as_ref(),
                    },
                    ctx,
                    state,
                    target,
                    origin,
                )?;
            }
            let mask_ref = n.mask.as_deref().and_then(|name| state.masks.get(name));
            let dl = bl.max(min_x).max(c_rect[0]);
            let dt = bt.max(min_y).max(c_rect[1]);
            let dr = br.min(max_x).min(c_rect[2]);
            let db = bb.min(max_y).min(c_rect[3]);
            if dr > dl && db > dt {
                for cy in dt..db {
                    let sy = (cy - bt) as usize;
                    let ty = (cy - oy) as usize;
                    for cx in dl..dr {
                        let sx = (cx - bl) as usize;
                        let tx = (cx - ox) as usize;
                        let s_off = 4 * (sy * bw as usize + sx);
                        let mut s = [
                            buf.data()[s_off],
                            buf.data()[s_off + 1],
                            buf.data()[s_off + 2],
                            buf.data()[s_off + 3],
                        ];
                        if s[3] == 0 {
                            continue;
                        }
                        if let Some(m) = mask_ref {
                            let ma = u16::from(m.at(cx, cy));
                            if ma == 0 {
                                continue;
                            }
                            for c in &mut s {
                                *c = ((u16::from(*c) * ma + 127) / 255) as u8;
                            }
                        }
                        let d_off = 4 * (ty * tw as usize + tx);
                        composite::blend(
                            &mut target.data_mut()[d_off..d_off + 4],
                            &s,
                            opacity,
                            n.blend.as_deref(),
                        );
                    }
                }
            }
            continue;
        }

        let source_tick = n.span.as_ref().map_or(ctx.local_tick, |s| {
            ctx.local_tick - s.start as f64 + s.offset as f64
        });
        let video_tick = n
            .span
            .as_ref()
            .map_or(ctx.local_tick.floor().max(0.) as u64, |s| {
                (ctx.local_tick - s.start as f64).floor().max(0.) as u64 + s.offset
            });

        // Additive elliptical light (supports both 2D and Camera3D + transparent composite groups)
        if n.form.as_deref() == Some("light")
            && let Shape::Rect(size) = n.shape
        {
            let [piv_x, piv_y] = n.pivot.unwrap_or_default();
            let (x, y, persp_scale) = if let Some(cam) = ctx
                .cam3d
                .filter(|_| ctx.scene.camera3d.is_some() || pose.has_3d())
            {
                let wp = cam.node_local_to_world(&pose, [-piv_x, -piv_y]);
                let Some((scr, depth)) = cam.project_world(wp) else {
                    continue;
                };
                (scr[0] as f32, scr[1] as f32, (cam.focal / depth) as f32)
            } else {
                let [px, py] = pose.map([-piv_x, -piv_y]);
                (
                    ctx.dx + px as f32 * ctx.scale,
                    ctx.dy + py as f32 * ctx.scale,
                    1.0f32,
                )
            };
            let [a, b] = size.map(|v| v as f32 * ctx.scale * persp_scale * 0.5);
            let m00 = pose.matrix[0] as f32 * a;
            let m01 = pose.matrix[1] as f32 * b;
            let m10 = pose.matrix[2] as f32 * a;
            let m11 = pose.matrix[3] as f32 * b;
            let det = m00 * m11 - m01 * m10;
            if !det.is_finite() || det.abs() <= 1e-9 {
                continue;
            }
            let rx = m00.hypot(m01);
            let ry = m10.hypot(m11);
            let left = ((x - rx).floor() as u32).max(min_x);
            let right = ((x + rx).ceil() as u32).min(max_x);
            let top = ((y - ry).floor() as u32).max(min_y);
            let bottom = ((y + ry).ceil() as u32).min(max_y);
            if right <= left || bottom <= top {
                continue;
            }
            state.work = state
                .work
                .saturating_add(u64::from(right - left) * u64::from(bottom - top));
            ensure!(state.work <= FRAME_WORK_BUDGET, "frame budget exceeded");
            let inv00 = m11 / det;
            let inv01 = -m01 / det;
            let inv10 = -m10 / det;
            let inv11 = m00 / det;
            let color = rgb(n.color).map(|v| linear_u8(v) * opacity);
            let tdata = target.data_mut();
            for j in top..bottom {
                let ty = (j - oy) as usize;
                for i in left..right {
                    let (vx, vy) = (i as f32 + 0.5 - x, j as f32 + 0.5 - y);
                    let lx = inv00 * vx + inv01 * vy;
                    let ly = inv10 * vx + inv11 * vy;
                    let r2 = lx * lx + ly * ly;
                    if !r2.is_finite() || r2 >= 1. {
                        continue;
                    }
                    let power = (1. - r2).powi(3);
                    let tx = (i - ox) as usize;
                    let start = 4 * (ty * tw as usize + tx);
                    let d = &mut tdata[start..start + 4];
                    if d[3] == 255 {
                        for (v, c) in d[..3].iter_mut().zip(color) {
                            *v = srgb((linear_u8(*v) + c * power).min(1.));
                        }
                    } else {
                        let lr = (color[0] * power).min(1.);
                        let lg = (color[1] * power).min(1.);
                        let lb = (color[2] * power).min(1.);
                        let energy = lr.max(lg).max(lb);
                        if energy > 1e-4 {
                            let da = d[3] as f32 / 255.;
                            let out_a = (da + energy * (1. - da)).clamp(0., 1.);
                            let out_a_u8 = (out_a * 255.).round().clamp(0., 255.) as u8;
                            if out_a_u8 > 0 {
                                let d_lin = if d[3] > 0 {
                                    let inv_d = 1.0 / d[3] as f32;
                                    [
                                        linear(d[0] as f32 * inv_d) * da,
                                        linear(d[1] as f32 * inv_d) * da,
                                        linear(d[2] as f32 * inv_d) * da,
                                    ]
                                } else {
                                    [0.0; 3]
                                };
                                let l_lin = [lr, lg, lb];
                                for c in 0..3 {
                                    let premul = (d_lin[c] + l_lin[c]).min(out_a);
                                    let straight = srgb((premul / out_a).clamp(0., 1.)) as f32;
                                    d[c] = ((straight * out_a_u8 as f32 + 127.) / 255.)
                                        .round()
                                        .min(out_a_u8 as f32)
                                        as u8;
                                }
                                d[3] = out_a_u8;
                            }
                        }
                    }
                }
            }
            continue;
        }

        let mut image: Option<(&str, &[u8])> = None;
        let path = match &n.shape {
            Shape::Group {} | Shape::Mesh { .. } => continue,
            Shape::Circle(radius) => {
                PathBuilder::from_circle(0., 0., *radius as f32).context("circle")?
            }
            Shape::Text { value, size, font } => {
                let font_bytes = ctx.assets.get(font).context("missing font")?;
                let layout = if let Some(style) = &n.typography {
                    if style.reveal.is_none() {
                        state
                            .cache
                            .text_path(font, font_bytes, value, *size as f32, Some(style))?
                    } else {
                        let len = n
                            .span
                            .as_ref()
                            .map_or(ctx.scene.end - ctx.scene.start, |s| s.end - s.start)
                            as f64;
                        let duration = style.seconds.map_or(len.min(48000.), |s| s * 48000.);
                        composite::styled(
                            font_bytes,
                            value,
                            *size as f32,
                            style,
                            (source_tick / duration).clamp(0., 1.) as f32,
                        )?
                    }
                } else {
                    state
                        .cache
                        .text_path(font, font_bytes, value, *size as f32, None)?
                };
                let Some(p) = layout else {
                    continue;
                };
                p
            }
            Shape::Image { size, .. } | Shape::Rect(size) => {
                if let Shape::Image { asset, .. } = &n.shape {
                    image = Some((
                        asset.as_str(),
                        ctx.assets.get(asset).context("missing image")?,
                    ));
                }
                let [a, b] = size.map(|x| x as f32);
                silhouette(n.form.as_deref().unwrap_or("rect"), a, b)?
            }
        };
        let b = path.bounds();
        let bold = match n.shape {
            Shape::Text { size, .. } if n.typography.as_ref().is_some_and(|s| s.bold) => {
                size as f32 * 0.045
            }
            _ => 0.,
        };
        let mut eff_pose = pose;
        let mut blur_val = eval_track_blur(n, pose, ctx.local_tick, ctx.movie.fps);
        let c_rect = clip_rect(ctx, n.clip);
        let image_needs_form_mask = image.is_some()
            && n.form
                .as_deref()
                .is_some_and(|f| f != "rect" && f != "light");

        // Native 3D Camera / 2.5D perspective warp when Camera3D is active or layer has Z/RotX/RotY.
        if let Some(cam) = ctx.cam3d
            && (ctx.scene.camera3d.is_some() || pose.has_3d())
        {
            let node_depth = cam.node_depth(&pose);
            let dof = cam.dof_blur(node_depth);
            let total_blur = (blur_val + dof).min(64.0);
            let planar_fast_path =
                cam.is_flat_orientation() && pose.rot_x.abs() <= 1e-6 && pose.rot_y.abs() <= 1e-6;
            if planar_fast_path {
                // Fast exact planar projection: flat un-tilted layers under an un-rotated
                // camera project with exact uniform perspective scale & translation, avoiding
                // software homography warping (3-5x faster!).
                if node_depth <= 1.0 {
                    continue;
                }
                let persp = cam.focal / node_depth;
                let mw = cam.movie_size[0];
                let mh = cam.movie_size[1];
                let wx = pose.joint[0] - mw * 0.5 - cam.cam_pos[0];
                let wy = pose.joint[1] - mh * 0.5 - cam.cam_pos[1];
                eff_pose.joint = [wx * persp + mw * 0.5, wy * persp + mh * 0.5];
                eff_pose.matrix = pose.matrix.map(|v| v * persp);
                eff_pose.scale = pose.scale * persp;
                blur_val = total_blur;
            } else {
                let local_fx_pad =
                    fx::extra_padding(n.fx.as_ref(), total_blur, ctx.scale) / ctx.scale.max(0.01);
                let local_pad = (local_fx_pad + bold + 2.0) as f64;
                let [piv_x, piv_y] = n.pivot.unwrap_or_default();
                let lx0 = f64::from(b.left()) - local_pad;
                let ly0 = f64::from(b.top()) - local_pad;
                let lx1 = f64::from(b.right()) + local_pad;
                let ly1 = f64::from(b.bottom()) + local_pad;
                let corners_local = [[lx0, ly0], [lx1, ly0], [lx1, ly1], [lx0, ly1]];
                let mut cam_corners = [[0.0; 3]; 4];
                let mut any_front = false;
                for (i, [lx, ly]) in corners_local.into_iter().enumerate() {
                    let wp = cam.node_local_to_world(&pose, [lx - piv_x, ly - piv_y]);
                    let cp = cam.world_to_camera(wp);
                    if cp[2] > 1.0 {
                        any_front = true;
                    }
                    cam_corners[i] = cp;
                }
                if any_front {
                    let res_scale = (f64::from(ctx.scale)
                        * pose.effective_scale().clamp(0.25, 4.0))
                    .clamp(0.25, 3.0);
                    let lw = ((lx1 - lx0) * res_scale).ceil().clamp(1.0, 2048.0) as u32;
                    let lh = ((ly1 - ly0) * res_scale).ceil().clamp(1.0, 2048.0) as u32;
                    state.work = state.work.saturating_add(u64::from(lw) * u64::from(lh));
                    ensure!(state.work <= FRAME_WORK_BUDGET, "frame budget exceeded");
                    if let Some(mut local_tile) = Pixmap::new(lw, lh) {
                        let sx_t = lw as f32 / (lx1 - lx0) as f32;
                        let sy_t = lh as f32 / (ly1 - ly0) as f32;
                        let local_xf = Transform::from_scale(sx_t, sy_t)
                            .pre_translate(-(lx0 as f32), -(ly0 as f32));
                        if let Some((alias, bytes)) = image {
                            let transform = local_xf.pre_translate(b.left(), b.top());
                            let form_mask = if image_needs_form_mask {
                                Mask::new(lw, lh).map(|mut m| {
                                    m.fill_path(&path, FillRule::Winding, true, local_xf);
                                    m
                                })
                            } else {
                                None
                            };
                            if aiv_assets::is_png(bytes) {
                                let img = state.cache.png(alias, bytes)?;
                                local_tile.draw_pixmap(
                                    0,
                                    0,
                                    img.as_ref(),
                                    &PixmapPaint::default(),
                                    transform.pre_scale(
                                        b.width() / img.width() as f32,
                                        b.height() / img.height() as f32,
                                    ),
                                    form_mask.as_ref(),
                                );
                            } else if aiv_assets::footage::is_video(bytes) {
                                let img = state.cache.video(alias, bytes, video_tick)?;
                                local_tile.draw_pixmap(
                                    0,
                                    0,
                                    img.as_ref(),
                                    &PixmapPaint::default(),
                                    transform.pre_scale(
                                        b.width() / img.width() as f32,
                                        b.height() / img.height() as f32,
                                    ),
                                    form_mask.as_ref(),
                                );
                            } else if aiv_assets::cel::is_cel(bytes) {
                                let img = state.cache.cel(alias, bytes, video_tick)?;
                                local_tile.draw_pixmap(
                                    0,
                                    0,
                                    img.as_ref(),
                                    &PixmapPaint::default(),
                                    transform.pre_scale(
                                        b.width() / img.width() as f32,
                                        b.height() / img.height() as f32,
                                    ),
                                    form_mask.as_ref(),
                                );
                            } else {
                                let tree = state.cache.svg(alias, bytes)?;
                                aiv_assets::draw_svg_tree(
                                    tree,
                                    [b.width(), b.height()],
                                    transform,
                                    &mut local_tile,
                                );
                                if let Some(fm) = form_mask.as_ref() {
                                    for (px, &ma) in
                                        local_tile.data_mut().chunks_exact_mut(4).zip(fm.data())
                                    {
                                        let m = u16::from(ma);
                                        for c in px {
                                            *c = ((u16::from(*c) * m + 127) / 255) as u8;
                                        }
                                    }
                                }
                            }
                        } else {
                            let mut paint = Paint::default();
                            let [r, g, blue] = rgb(n.color);
                            if let Some(end) = n.gradient
                                && b.top() != b.bottom()
                            {
                                let [r2, g2, b2] = rgb(end);
                                paint.shader = LinearGradient::new(
                                    tiny_skia::Point::from_xy(0., b.top()),
                                    tiny_skia::Point::from_xy(0., b.bottom()),
                                    vec![
                                        GradientStop::new(0., Color::from_rgba8(r, g, blue, 255)),
                                        GradientStop::new(1., Color::from_rgba8(r2, g2, b2, 255)),
                                    ],
                                    SpreadMode::Pad,
                                    Transform::identity(),
                                )
                                .context("invalid gradient")?;
                            } else {
                                paint.set_color_rgba8(r, g, blue, 255);
                            }
                            local_tile.fill_path(&path, &paint, FillRule::Winding, local_xf, None);
                            if bold > 0. {
                                local_tile.stroke_path(
                                    &path,
                                    &paint,
                                    &Stroke {
                                        width: bold,
                                        line_join: LineJoin::Round,
                                        ..Default::default()
                                    },
                                    local_xf,
                                    None,
                                );
                            }
                        }
                        if n.fx.is_some() || total_blur > 0.0 {
                            fx::apply(&mut local_tile, n.fx.as_ref(), total_blur, sx_t);
                        }
                        let bounds_clip = [
                            min_x.max(c_rect[0]),
                            min_y.max(c_rect[1]),
                            max_x.min(c_rect[2]),
                            max_y.min(c_rect[3]),
                        ];
                        let remaining = FRAME_WORK_BUDGET.saturating_sub(state.work);
                        if let Some((wl, wt, warped)) = cam3d::warp_tile_camera_quad(
                            &local_tile,
                            &cam,
                            cam_corners,
                            bounds_clip,
                            remaining,
                        ) {
                            let (wi, hi) = (warped.width(), warped.height());
                            state.work = state.work.saturating_add(u64::from(wi) * u64::from(hi));
                            ensure!(state.work <= FRAME_WORK_BUDGET, "frame budget exceeded");
                            if is_source {
                                state.mask_bytes = state
                                    .mask_bytes
                                    .saturating_add(u64::from(wi) * u64::from(hi));
                                ensure!(
                                    state.mask_bytes <= 32 * 1024 * 1024,
                                    "mask budget exceeded"
                                );
                                let alpha = warped
                                    .data()
                                    .chunks_exact(4)
                                    .map(|v| (v[3] as f32 * opacity).round() as u8)
                                    .collect();
                                state.masks.insert(
                                    &n.id,
                                    composite::Matte {
                                        x: wl,
                                        y: wt,
                                        w: wi,
                                        h: hi,
                                        alpha,
                                    },
                                );
                                continue;
                            }
                            if let Some(style) = &n.shadow {
                                let alpha: Vec<u8> =
                                    warped.data().chunks_exact(4).map(|v| v[3]).collect();
                                let mask_opt = n
                                    .mask
                                    .as_deref()
                                    .and_then(|name| state.masks.get(name))
                                    .map(|m| composite::Matte {
                                        x: m.x,
                                        y: m.y,
                                        w: m.w,
                                        h: m.h,
                                        alpha: m.alpha.clone(),
                                    });
                                composite_shadow_from_alpha(
                                    &CompositeShadow {
                                        alpha: &alpha,
                                        rect: [wl, wt, wi, hi],
                                        style,
                                        opacity,
                                        clip: bounds_clip,
                                        mask: mask_opt.as_ref(),
                                    },
                                    ctx,
                                    state,
                                    target,
                                    origin,
                                )?;
                            }
                            let mask_ref = n.mask.as_deref().and_then(|name| state.masks.get(name));
                            for (i, row) in warped.data().chunks_exact(wi as usize * 4).enumerate()
                            {
                                let cy = wt + i as u32;
                                if cy < min_y || cy >= max_y {
                                    continue;
                                }
                                let offset =
                                    4 * (((cy - oy) as usize) * tw as usize + (wl - ox) as usize);
                                for (px_i, (d, s)) in target.data_mut()[offset..]
                                    .chunks_exact_mut(4)
                                    .zip(row.chunks_exact(4))
                                    .enumerate()
                                {
                                    if s[3] == 0 {
                                        continue;
                                    }
                                    let mut spx = [s[0], s[1], s[2], s[3]];
                                    if let Some(m) = mask_ref {
                                        let ma = u16::from(m.at(wl + px_i as u32, cy));
                                        if ma == 0 {
                                            continue;
                                        }
                                        for c in &mut spx {
                                            *c = ((u16::from(*c) * ma + 127) / 255) as u8;
                                        }
                                    }
                                    composite::blend(d, &spx, opacity, n.blend.as_deref());
                                }
                            }
                        }
                    }
                }
                continue;
            }
        }

        let zoom = ctx.scale * eff_pose.effective_scale() as f32;
        let fx_pad = fx::extra_padding(n.fx.as_ref(), blur_val, ctx.scale);

        // Offset the silhouette before clipping so a caster outside the canvas
        // can still cast a visible shadow. Only allocate a tile for its bounds.
        for shadow in n.shadow.iter().map(Some).chain(std::iter::once(None)) {
            let [sx, sy] = shadow.map_or([0., 0.], |s| s.offset.map(|v| v as f32 * ctx.scale));
            let blur = shadow.map_or(0, |s| (s.blur as f32 * ctx.scale).round().min(256.) as u32);
            let world = node_world_transform(ctx, n, eff_pose, [sx, sy]);
            let bounds = b.transform(world).context("invalid transform")?;
            let pad = if shadow.is_some() {
                blur as f32 + bold * zoom
            } else {
                fx_pad + bold * zoom
            };
            let l = ((bounds.left() - pad).floor() as u32)
                .max(min_x)
                .max(c_rect[0]);
            let top = ((bounds.top() - pad).floor() as u32)
                .max(min_y)
                .max(c_rect[1]);
            let right = ((bounds.right() + pad).ceil() as u32)
                .min(max_x)
                .min(c_rect[2]);
            let bottom = ((bounds.bottom() + pad).ceil() as u32)
                .min(max_y)
                .min(c_rect[3]);
            if right <= l || bottom <= top {
                continue;
            }
            let (wi, hi) = (right - l, bottom - top);
            state.work = state.work.saturating_add(wi as u64 * hi as u64);
            ensure!(state.work <= FRAME_WORK_BUDGET, "frame budget exceeded");
            let mut tile = Pixmap::new(wi, hi).context("tile")?;
            let local = world.post_translate(-(l as f32), -(top as f32));
            if let Some((alias, bytes)) = image {
                let transform = local.pre_translate(b.left(), b.top());
                let form_mask = if image_needs_form_mask {
                    Mask::new(wi, hi).map(|mut m| {
                        m.fill_path(&path, FillRule::Winding, true, local);
                        m
                    })
                } else {
                    None
                };
                if aiv_assets::is_png(bytes) {
                    let img = state.cache.png(alias, bytes)?;
                    tile.draw_pixmap(
                        0,
                        0,
                        img.as_ref(),
                        &PixmapPaint::default(),
                        transform.pre_scale(
                            b.width() / img.width() as f32,
                            b.height() / img.height() as f32,
                        ),
                        form_mask.as_ref(),
                    );
                } else if aiv_assets::footage::is_video(bytes) {
                    let img = state.cache.video(alias, bytes, video_tick)?;
                    tile.draw_pixmap(
                        0,
                        0,
                        img.as_ref(),
                        &PixmapPaint::default(),
                        transform.pre_scale(
                            b.width() / img.width() as f32,
                            b.height() / img.height() as f32,
                        ),
                        form_mask.as_ref(),
                    );
                } else if aiv_assets::cel::is_cel(bytes) {
                    let img = state.cache.cel(alias, bytes, video_tick)?;
                    tile.draw_pixmap(
                        0,
                        0,
                        img.as_ref(),
                        &PixmapPaint::default(),
                        transform.pre_scale(
                            b.width() / img.width() as f32,
                            b.height() / img.height() as f32,
                        ),
                        form_mask.as_ref(),
                    );
                } else {
                    let tree = state.cache.svg(alias, bytes)?;
                    aiv_assets::draw_svg_tree(tree, [b.width(), b.height()], transform, &mut tile);
                    if let Some(fm) = form_mask.as_ref() {
                        for (px, &ma) in tile.data_mut().chunks_exact_mut(4).zip(fm.data()) {
                            let m = u16::from(ma);
                            for c in px {
                                *c = ((u16::from(*c) * m + 127) / 255) as u8;
                            }
                        }
                    }
                }
            } else {
                let mut paint = Paint::default();
                let [r, g, blue] = rgb(n.color);
                if let Some(end) = n.gradient
                    && b.top() != b.bottom()
                {
                    let [r2, g2, b2] = rgb(end);
                    paint.shader = LinearGradient::new(
                        tiny_skia::Point::from_xy(0., b.top()),
                        tiny_skia::Point::from_xy(0., b.bottom()),
                        vec![
                            GradientStop::new(0., Color::from_rgba8(r, g, blue, 255)),
                            GradientStop::new(1., Color::from_rgba8(r2, g2, b2, 255)),
                        ],
                        SpreadMode::Pad,
                        Transform::identity(),
                    )
                    .context("invalid gradient")?;
                } else {
                    paint.set_color_rgba8(r, g, blue, 255);
                }
                tile.fill_path(&path, &paint, FillRule::Winding, local, None);
                if bold > 0. {
                    tile.stroke_path(
                        &path,
                        &paint,
                        &Stroke {
                            width: bold,
                            line_join: LineJoin::Round,
                            ..Default::default()
                        },
                        local,
                        None,
                    );
                }
            }
            if is_source {
                if n.fx.is_some() || blur_val > 0.0 {
                    fx::apply(&mut tile, n.fx.as_ref(), blur_val, ctx.scale);
                }
                state.mask_bytes = state
                    .mask_bytes
                    .saturating_add(u64::from(wi) * u64::from(hi));
                ensure!(state.mask_bytes <= 32 * 1024 * 1024, "mask budget exceeded");
                let alpha = tile
                    .data()
                    .chunks_exact(4)
                    .map(|v| (v[3] as f32 * opacity).round() as u8)
                    .collect();
                state.masks.insert(
                    &n.id,
                    composite::Matte {
                        x: l,
                        y: top,
                        w: wi,
                        h: hi,
                        alpha,
                    },
                );
                break;
            }
            let mask = n.mask.as_deref().and_then(|name| state.masks.get(name));
            if let Some(style) = shadow {
                let [r, g, b] = rgb(style.color);
                let mut alpha = tile
                    .data()
                    .chunks_exact(4)
                    .map(|v| v[3])
                    .collect::<Vec<_>>();
                if blur > 0 {
                    let mut scratch = vec![0; alpha.len()];
                    for radius in [blur.div_ceil(2), blur / 2] {
                        if radius == 0 {
                            continue;
                        }
                        box_pass(&alpha, &mut scratch, wi as usize, radius as usize);
                        box_pass(&scratch, &mut alpha, hi as usize, radius as usize);
                    }
                }
                if let Some(mask) = mask {
                    for (i, a) in alpha.iter_mut().enumerate() {
                        let m = u16::from(mask.at(l + i as u32 % wi, top + i as u32 / wi));
                        *a = ((u16::from(*a) * m + 127) / 255) as u8;
                    }
                }
                let tint = [r, g, b, 255];
                for (i, row) in alpha.chunks_exact(wi as usize).enumerate() {
                    let offset = 4 * (((top - oy) as usize + i) * tw as usize + (l - ox) as usize);
                    for (d, &a) in target.data_mut()[offset..].chunks_exact_mut(4).zip(row) {
                        if a != 0 {
                            composite::blend(
                                d,
                                &tint,
                                opacity * style.opacity as f32 * a as f32 / 255.,
                                None,
                            );
                        }
                    }
                }
                continue;
            }
            if let Some(mask) = mask {
                for (i, px) in tile.data_mut().chunks_exact_mut(4).enumerate() {
                    let a = u16::from(mask.at(l + i as u32 % wi, top + i as u32 / wi));
                    for c in px {
                        *c = ((u16::from(*c) * a + 127) / 255) as u8;
                    }
                }
            }
            if n.fx.is_some() || blur_val > 0.0 {
                fx::apply(&mut tile, n.fx.as_ref(), blur_val, ctx.scale);
            }
            for (i, row) in tile.data().chunks_exact(wi as usize * 4).enumerate() {
                let offset = 4 * (((top - oy) as usize + i) * tw as usize + (l - ox) as usize);
                for (d, s) in target.data_mut()[offset..]
                    .chunks_exact_mut(4)
                    .zip(row.chunks_exact(4))
                {
                    composite::blend(d, s, opacity, n.blend.as_deref())
                }
            }
        }
    }
    Ok(())
}

fn render_at(
    m: &Movie,
    assets: &Assets,
    t: f64,
    [w, h]: [u32; 2],
    cache: &mut Cache,
) -> Result<Pixmap> {
    ensure!(t >= 0. && t < m.duration as f64, "time outside movie");
    ensure!(
        w > 0 && h > 0 && w <= 8192 && h <= 8192 && w * h <= 16777216,
        "canvas budget exceeded"
    );
    let mut out = Pixmap::new(w, h).context("canvas")?;
    let Some(scene) = m.scene_at(t) else {
        out.fill(Color::BLACK);
        return Ok(out);
    };
    let scale = (w as f32 / m.size[0] as f32).min(h as f32 / m.size[1] as f32);
    let dx = (w as f32 - scale * m.size[0] as f32) / 2.;
    let dy = (h as f32 - scale * m.size[1] as f32) / 2.;
    let [r, g, b] = rgb(scene.background);
    let x0 = dx.round() as u32;
    let y0 = dy.round() as u32;
    if x0 == 0 && y0 == 0 {
        out.fill(Color::from_rgba8(r, g, b, 255))
    } else {
        out.fill(Color::BLACK);
        for y in y0..h - y0 {
            for x in x0..w - x0 {
                out.pixels_mut()[(y * w + x) as usize] =
                    PremultipliedColorU8::from_rgba(r, g, b, 255).unwrap();
            }
        }
    }
    let local_tick = t - scene.start as f64;
    let poses = scene.poses_with_fps(local_tick, m.fps)?;
    let names: std::collections::BTreeMap<&str, usize> = scene
        .nodes
        .iter()
        .enumerate()
        .map(|(i, n)| (n.id.as_str(), i))
        .collect();
    let owners: Vec<Option<usize>> = (0..scene.nodes.len())
        .map(|i| {
            let mut cur = scene.nodes[i].parent.as_deref();
            while let Some(pid) = cur {
                let &pi = names.get(pid)?;
                if scene.nodes[pi].composite {
                    return Some(pi);
                }
                cur = scene.nodes[pi].parent.as_deref();
            }
            None
        })
        .collect();
    let sources: std::collections::BTreeSet<_> = scene
        .nodes
        .iter()
        .filter_map(|n| n.mask.as_deref())
        .collect();
    let has_3d = scene.camera3d.is_some()
        || poses.iter().any(Pose::has_3d)
        || scene
            .nodes
            .iter()
            .any(|n| matches!(n.shape, Shape::Mesh { .. }));
    let cam3d = has_3d.then(|| {
        let st = scene
            .camera3d
            .as_ref()
            .map_or_else(|| Camera3D::default().at(local_tick), |c| c.at(local_tick));
        cam3d::Camera3DView::new(st, m.size, scale, [dx, dy])
    });
    let ctx = RenderCtx {
        movie: m,
        scene,
        assets,
        poses,
        owners,
        sources,
        local_tick,
        scale,
        dx,
        dy,
        canvas: [w, h],
        margin: [x0, y0],
        cam3d,
    };
    let mut state = RenderState {
        cache,
        masks: std::collections::BTreeMap::new(),
        mask_bytes: 0,
        work: 0,
    };
    render_level(&ctx, &mut state, None, &mut out, [0, 0])?;
    if let Some(g) = &scene.grade {
        composite::grade(
            &mut out,
            g,
            [x0, y0],
            (t * m.fps[0] as f64 / 48000. / m.fps[1] as f64).floor() as u32,
            scale,
        );
    }
    Ok(out)
}

// Sliding sums with transparent edges. Transpose on write for the vertical pass.
fn box_pass(src: &[u8], dst: &mut [u8], width: usize, radius: usize) {
    let height = src.len() / width;
    let divisor = (2 * radius + 1) as u32;
    for (y, row) in src.chunks_exact(width).enumerate() {
        let mut sum: u32 = row.iter().take(radius).map(|&v| u32::from(v)).sum();
        for x in 0..width {
            if let Some(v) = row.get(x + radius) {
                sum += u32::from(*v);
            }
            if x > radius {
                sum -= u32::from(row[x - radius - 1]);
            }
            dst[x * height + y] = ((sum + divisor / 2) / divisor) as u8;
        }
    }
}

/// Return the same shaped ink bounds used for centering the rendered text.
pub fn text_size(font: &[u8], value: &str, size: f32) -> Result<[f32; 2]> {
    styled_text_size(font, value, size, None)
}
pub fn styled_text_size(
    font: &[u8],
    value: &str,
    size: f32,
    style: Option<&Typography>,
) -> Result<[f32; 2]> {
    let path = if let Some(s) = style {
        composite::styled(font, value, size, s, 1.)?
    } else {
        text(font, value, size)?
    };
    Ok(path
        .map(|p| [p.bounds().width(), p.bounds().height()])
        .unwrap_or([size, size]))
}
