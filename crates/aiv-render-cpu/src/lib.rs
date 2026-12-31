mod composite;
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
fn linear(x: f32) -> f32 {
    if x <= 0.04045 {
        x / 12.92
    } else {
        ((x + 0.055) / 1.055).powf(2.4)
    }
}
fn srgb(x: f32) -> u8 {
    let v = if x <= 0.0031308 {
        x * 12.92
    } else {
        1.055 * x.powf(1. / 2.4) - 0.055
    };
    (v * 255.).round() as u8
}
fn over(dst: &mut [u8], src: &[u8], opacity: f32) {
    match src[3] {
        0 => (),
        255 if opacity == 1. => dst[..3].copy_from_slice(&src[..3]),
        alpha => {
            let a = opacity * alpha as f32 / 255.;
            for i in 0..3 {
                dst[i] = srgb(
                    a * linear(src[i] as f32 / alpha as f32)
                        + (1. - a) * linear(dst[i] as f32 / 255.),
                )
            }
        }
    }
}
const MAX_CACHE_BYTES: usize = 128 * 1024 * 1024;
const MAX_VIDEO_BYTES: usize = 64 * 1024 * 1024;
const MAX_VIDEO_FRAMES: usize = 16;
const MAX_SVG_ENTRIES: usize = 128;
const MAX_TEXT_ENTRIES: usize = 256;

type AssetKey = (String, usize, u64, u64);
type StyleKey = (u64, u64, Option<String>, bool);
type TextKey = (AssetKey, String, u32, Option<StyleKey>);

fn asset_key(alias: &str, bytes: &[u8]) -> AssetKey {
    let mut h1 = 0xcbf2_9ce4_8422_2325u64;
    let mut h2 = 0x8422_2325_cbf2_9ce4u64;
    let mut chunks = bytes.chunks_exact(8);
    for chunk in &mut chunks {
        let word = u64::from_le_bytes(chunk.try_into().unwrap());
        h1 ^= word;
        h1 = h1.wrapping_mul(0x0000_0100_0000_01b3);
        h2 = h2.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ word;
        h2 = h2.rotate_left(13);
    }
    for &b in chunks.remainder() {
        h1 ^= u64::from(b);
        h1 = h1.wrapping_mul(0x0000_0100_0000_01b3);
        h2 = h2.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ u64::from(b);
        h2 = h2.rotate_left(13);
    }
    (alias.to_owned(), bytes.len(), h1, h2)
}

/// Bounded cross-frame cache for decoded raster images, parsed SVG trees,
/// decoded video frames, and statically shaped text paths.
#[derive(Default)]
pub struct Cache {
    pngs: std::collections::HashMap<AssetKey, Pixmap>,
    svgs: std::collections::HashMap<AssetKey, aiv_assets::SvgTree>,
    videos: std::collections::HashMap<(AssetKey, u64), Pixmap>,
    texts: std::collections::HashMap<TextKey, Option<Path>>,
    png_bytes: usize,
    video_bytes: usize,
}

impl Cache {
    pub fn clear(&mut self) {
        self.pngs.clear();
        self.svgs.clear();
        self.videos.clear();
        self.texts.clear();
        self.png_bytes = 0;
        self.video_bytes = 0;
    }

    pub fn len(&self) -> usize {
        self.pngs.len() + self.svgs.len() + self.videos.len() + self.texts.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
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
        let previous = render_at(m, assets, (scene.start - 1) as f64, size, cache)?;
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
    let mut work = 0u64;
    let local_tick = t - scene.start as f64;
    let poses = scene.poses(local_tick)?;
    let sources: std::collections::BTreeSet<_> = scene
        .nodes
        .iter()
        .filter_map(|n| n.mask.as_deref())
        .collect();
    let mut masks = std::collections::BTreeMap::<&str, composite::Matte>::new();
    let mut mask_bytes = 0u64;
    let mut order: Vec<_> = scene.nodes.iter().zip(poses).collect();
    if !sources.is_empty() {
        order.sort_by_key(|(n, _)| !sources.contains(n.id.as_str()));
    }
    for (n, pose) in order {
        let source = sources.contains(n.id.as_str());
        let mask = if let Some(name) = &n.mask {
            let Some(m) = masks.get(name.as_str()) else {
                continue;
            };
            Some(m)
        } else {
            None
        };
        if pose.opacity == 0. || matches!(n.shape, Shape::Group {}) {
            continue;
        }
        let source_tick = n.span.as_ref().map_or(local_tick, |s| {
            local_tick - s.start as f64 + s.offset as f64
        });
        let video_tick = n
            .span
            .as_ref()
            .map_or(local_tick.floor().max(0.) as u64, |s| {
                (local_tick - s.start as f64).floor().max(0.) as u64 + s.offset
            });
        let [x, y] = pose.map(n.pivot.unwrap_or_default().map(|v| -v));
        let (x, y) = (dx + x as f32 * scale, dy + y as f32 * scale);
        // A light adds energy to the layers already painted, in linear RGB.
        if n.form.as_deref() == Some("light")
            && let Shape::Rect(size) = n.shape
        {
            let [a, b] = size.map(|v| v as f32 * scale * pose.scale as f32 * 0.5);
            if !(a > 0. && b > 0.) {
                continue;
            }
            let (sin, cos) = (pose.angle as f32).to_radians().sin_cos();
            let rx = (a * cos).hypot(b * sin);
            let ry = (b * cos).hypot(a * sin);
            let left = ((x - rx).floor() as u32).max(x0);
            let right = ((x + rx).ceil() as u32).min(w - x0);
            let top = ((y - ry).floor() as u32).max(y0);
            let bottom = ((y + ry).ceil() as u32).min(h - y0);
            work += u64::from(right.saturating_sub(left)) * u64::from(bottom.saturating_sub(top));
            ensure!(work <= 128 * 1024 * 1024, "frame budget exceeded");
            let color = rgb(n.color).map(|v| linear(v as f32 / 255.) * pose.opacity as f32);
            for j in top..bottom {
                for i in left..right {
                    let (vx, vy) = (i as f32 + 0.5 - x, j as f32 + 0.5 - y);
                    let r2 =
                        ((cos * vx + sin * vy) / a).powi(2) + ((cos * vy - sin * vx) / b).powi(2);
                    if !r2.is_finite() || r2 >= 1. {
                        continue;
                    }
                    let power = (1. - r2).powi(3);
                    let start = ((j * w + i) * 4) as usize;
                    for (v, c) in out.data_mut()[start..start + 3].iter_mut().zip(color) {
                        *v = srgb((linear(*v as f32 / 255.) + c * power).min(1.));
                    }
                }
            }
            continue;
        }
        let mut image: Option<(&str, &[u8])> = None;
        let path = match &n.shape {
            Shape::Group {} => continue,
            Shape::Circle(radius) => {
                PathBuilder::from_circle(0., 0., *radius as f32).context("circle")?
            }
            Shape::Text { value, size, font } => {
                let font_bytes = assets.get(font).context("missing font")?;
                let layout = if let Some(style) = &n.typography {
                    if style.reveal.is_none() {
                        cache.text_path(font, font_bytes, value, *size as f32, Some(style))?
                    } else {
                        let len = n
                            .span
                            .as_ref()
                            .map_or(scene.end - scene.start, |s| s.end - s.start)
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
                    cache.text_path(font, font_bytes, value, *size as f32, None)?
                };
                let Some(p) = layout else {
                    continue;
                };
                p
            }
            Shape::Image { size, .. } | Shape::Rect(size) => {
                if let Shape::Image { asset, .. } = &n.shape {
                    image = Some((asset.as_str(), assets.get(asset).context("missing image")?));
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
        let opacity = pose.opacity as f32;
        let zoom = scale * pose.scale as f32;
        let (sin, cos) = (pose.angle as f32).to_radians().sin_cos();
        // Offset the silhouette before clipping so a caster outside the canvas
        // can still cast a visible shadow. Only allocate a tile for its bounds.
        for shadow in n.shadow.iter().map(Some).chain(std::iter::once(None)) {
            let [sx, sy] = shadow.map_or([0., 0.], |s| s.offset.map(|v| v as f32 * scale));
            let blur = shadow.map_or(0, |s| (s.blur as f32 * scale).round().min(256.) as u32);
            let (x, y) = (x + sx, y + sy);
            let world = Transform::from_row(zoom * cos, zoom * sin, -zoom * sin, zoom * cos, x, y);
            let bounds = b.transform(world).context("invalid transform")?;
            let pad = blur as f32 + bold * zoom;
            let [cx, cy, cr, cb] = if let Some([a, b, w, h]) = n.clip {
                [
                    (dx + a as f32 * scale).round() as u32,
                    (dy + b as f32 * scale).round() as u32,
                    (dx + (a + w) as f32 * scale).round() as u32,
                    (dy + (b + h) as f32 * scale).round() as u32,
                ]
            } else {
                [0, 0, w, h]
            };
            let l = ((bounds.left() - pad).floor() as u32).max(x0).max(cx);
            let top = ((bounds.top() - pad).floor() as u32).max(y0).max(cy);
            let right = ((bounds.right() + pad).ceil() as u32).min(w - x0).min(cr);
            let bottom = ((bounds.bottom() + pad).ceil() as u32).min(h - y0).min(cb);
            if right <= l || bottom <= top {
                continue;
            }
            let (wi, hi) = (right - l, bottom - top);
            work += wi as u64 * hi as u64;
            ensure!(work <= 128 * 1024 * 1024, "frame budget exceeded");
            let mut tile = Pixmap::new(wi, hi).context("tile")?;
            let local = world.post_translate(-(l as f32), -(top as f32));
            if let Some((alias, bytes)) = image {
                let transform = local.pre_translate(b.left(), b.top());
                if aiv_assets::is_png(bytes) {
                    let img = cache.png(alias, bytes)?;
                    tile.draw_pixmap(
                        0,
                        0,
                        img.as_ref(),
                        &PixmapPaint::default(),
                        transform.pre_scale(
                            b.width() / img.width() as f32,
                            b.height() / img.height() as f32,
                        ),
                        None,
                    );
                } else if aiv_assets::footage::is_video(bytes) {
                    let img = cache.video(alias, bytes, video_tick)?;
                    tile.draw_pixmap(
                        0,
                        0,
                        img.as_ref(),
                        &PixmapPaint::default(),
                        transform.pre_scale(
                            b.width() / img.width() as f32,
                            b.height() / img.height() as f32,
                        ),
                        None,
                    );
                } else {
                    let tree = cache.svg(alias, bytes)?;
                    aiv_assets::draw_svg_tree(tree, [b.width(), b.height()], transform, &mut tile);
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
            if source {
                mask_bytes += u64::from(wi) * u64::from(hi);
                ensure!(mask_bytes <= 32 * 1024 * 1024, "mask budget exceeded");
                let alpha = tile
                    .data()
                    .chunks_exact(4)
                    .map(|v| (v[3] as f32 * opacity).round() as u8)
                    .collect();
                masks.insert(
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
                    let offset = 4 * ((top as usize + i) * w as usize + l as usize);
                    for (d, &a) in out.data_mut()[offset..].chunks_exact_mut(4).zip(row) {
                        if a != 0 {
                            over(d, &tint, opacity * style.opacity as f32 * a as f32 / 255.);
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
            for (i, row) in tile.data().chunks_exact(wi as usize * 4).enumerate() {
                let offset = 4 * ((top as usize + i) * w as usize + l as usize);
                for (d, s) in out.data_mut()[offset..]
                    .chunks_exact_mut(4)
                    .zip(row.chunks_exact(4))
                {
                    composite::blend(d, s, opacity, n.blend.as_deref())
                }
            }
        }
    }
    if let Some(g) = &scene.grade {
        composite::grade(
            &mut out,
            g,
            [x0, y0],
            (t * m.fps[0] as f64 / 48000. / m.fps[1] as f64).floor() as u32,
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
