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
/// All frames are evaluated independently. Rasterize only the visible object bounds.
pub fn render(m: &Movie, assets: &Assets, t: f64, size: [u32; 2]) -> Result<Pixmap> {
    let mut current = render_at(m, assets, t, size)?;
    if let Some(scene) = m
        .scenes
        .iter()
        .find(|s| s.start as f64 <= t && t < s.end as f64)
        && let Some(tr) = &scene.transition
        && t < (scene.start + tr.duration) as f64
    {
        let previous = render_at(m, assets, (scene.start - 1) as f64, size)?;
        let u = ((t - scene.start as f64) / tr.duration as f64) as f32;
        for (i, (dest, src)) in current
            .data_mut()
            .chunks_exact_mut(4)
            .zip(previous.data().chunks_exact(4))
            .enumerate()
        {
            if tr.kind == "wipe" {
                if (i % size[0] as usize) as f32 >= u * size[0] as f32 {
                    dest.copy_from_slice(src)
                }
            } else {
                over(dest, src, 1. - u)
            }
        }
    }
    Ok(current)
}
fn render_at(m: &Movie, assets: &Assets, t: f64, [w, h]: [u32; 2]) -> Result<Pixmap> {
    ensure!(t >= 0. && t < m.duration as f64, "time outside movie");
    ensure!(
        w > 0 && h > 0 && w <= 8192 && h <= 8192 && w * h <= 16777216,
        "canvas budget exceeded"
    );
    let mut out = Pixmap::new(w, h).context("canvas")?;
    out.fill(Color::BLACK);
    let Some(scene) = m
        .scenes
        .iter()
        .find(|s| t >= s.start as f64 && t < s.end as f64)
    else {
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
        for y in y0..h - y0 {
            for x in x0..w - x0 {
                out.pixels_mut()[(y * w + x) as usize] =
                    PremultipliedColorU8::from_rgba(r, g, b, 255).unwrap();
            }
        }
    }
    let mut work = 0u64;
    for n in &scene.nodes {
        let local_tick = t - scene.start as f64;
        if n.span
            .as_ref()
            .is_some_and(|s| local_tick < s.start as f64 || local_tick >= s.end as f64)
        {
            continue;
        }
        let source_tick = n.span.as_ref().map_or(local_tick, |s| {
            local_tick - s.start as f64 + s.offset as f64
        });
        let [x, y] = n.position(t - scene.start as f64);
        let (x, y) = (dx + x as f32 * scale, dy + y as f32 * scale);
        let mut image = None;
        let path = match &n.shape {
            Shape::Circle(radius) => {
                PathBuilder::from_circle(0., 0., *radius as f32).context("circle")?
            }
            Shape::Text { value, size, font } => {
                let Some(p) = text(
                    assets.get(font).context("missing font")?,
                    value,
                    *size as f32,
                )?
                else {
                    continue;
                };
                p
            }
            Shape::Image { size, .. } | Shape::Rect(size) => {
                if let Shape::Image { asset, .. } = &n.shape {
                    image = Some(assets.get(asset).context("missing image")?);
                }
                let [a, b] = size.map(|x| x as f32);
                silhouette(n.form.as_deref().unwrap_or("rect"), a, b)?
            }
        };
        let b = path.bounds();
        let value = |key: &str, default: f32| {
            n.tracks
                .get(key)
                .map_or(default, |v| v.at(t - scene.start as f64) as f32)
        };
        let opacity = value("opacity", 1.);
        if opacity == 0. {
            continue;
        }
        let zoom = scale * value("scale", 1.);
        let (sin, cos) = value("rotation", 0.).to_radians().sin_cos();
        let world = Transform::from_row(zoom * cos, zoom * sin, -zoom * sin, zoom * cos, x, y);
        let bounds = b.transform(world).context("invalid transform")?;
        let l = (bounds.left().floor() as u32).max(x0);
        let top = (bounds.top().floor() as u32).max(y0);
        let right = (bounds.right().ceil() as u32).min(w - x0);
        let bottom = (bounds.bottom().ceil() as u32).min(h - y0);
        if right <= l || bottom <= top {
            continue;
        }
        let (wi, hi) = (right - l, bottom - top);
        work += wi as u64 * hi as u64;
        ensure!(work <= 128 * 1024 * 1024, "frame budget exceeded");
        let mut tile = Pixmap::new(wi, hi).context("tile")?;
        let local = world.post_translate(-(l as f32), -(top as f32));
        if let Some(bytes) = image {
            let transform = local.pre_translate(b.left(), b.top());
            if aiv_assets::is_png(bytes) || aiv_assets::footage::is_video(bytes) {
                let img = if aiv_assets::is_png(bytes) {
                    Pixmap::decode_png(bytes)?
                } else {
                    aiv_assets::footage::frame(bytes, source_tick as u64)?
                };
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
                aiv_assets::draw_svg(bytes, [b.width(), b.height()], transform, &mut tile)?;
            }
        } else {
            let mut paint = Paint::default();
            let [r, g, blue] = rgb(n.color);
            if let Some(end) = n.gradient {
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
        }
        for (i, row) in tile.data().chunks_exact(wi as usize * 4).enumerate() {
            let offset = 4 * ((top as usize + i) * w as usize + l as usize);
            for (d, s) in out.data_mut()[offset..]
                .chunks_exact_mut(4)
                .zip(row.chunks_exact(4))
            {
                over(d, s, opacity)
            }
        }
    }
    Ok(out)
}

/// Return the same shaped ink bounds used for centering the rendered text.
pub fn text_size(font: &[u8], value: &str, size: f32) -> Result<[f32; 2]> {
    Ok(text(font, value, size)?
        .map(|p| [p.bounds().width(), p.bounds().height()])
        .unwrap_or([size, size]))
}
