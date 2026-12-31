//! Contact sheet renderer with timestamp badges and optional bounding-box / pivot / safe-area debug overlays.
//!
//! Lets multimodal AI models (Gemini, Claude, ChatGPT, or MCP agents) inspect an entire
//! movie's pacing, staging, rig joints, and framing in one single image.
use super::{Cache, render_cached};
use aiv_assets::Assets;
use aiv_ir::{Movie, Node, Pose, Scene, Shape};
use anyhow::{Context, Result, ensure};
use std::collections::BTreeSet;
use tiny_skia::{Color, Pixmap};

const TICKS: f64 = 48_000.0;

#[derive(Clone, Debug)]
pub struct SheetOptions {
    pub samples: usize,
    pub cols: usize,
    pub tile_size: [u32; 2],
    pub overlay: bool,
    /// Optional explicit timestamps in seconds (overrides `samples` when non-empty).
    pub times: Vec<f64>,
}

impl Default for SheetOptions {
    fn default() -> Self {
        Self {
            samples: 6,
            cols: 3,
            tile_size: [426, 240],
            overlay: false,
            times: Vec::new(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct SheetPanel {
    pub index: usize,
    pub time_sec: f64,
    pub scene_id: String,
    pub rect: [u32; 4],
}

pub struct ContactSheet {
    pub pixmap: Pixmap,
    pub panels: Vec<SheetPanel>,
}

fn active_scene(movie: &Movie, tick: f64) -> Option<(&Scene, f64)> {
    let clamped = tick.clamp(0.0, movie.duration.saturating_sub(1) as f64);
    for s in &movie.scenes {
        if clamped >= s.start as f64 && clamped < s.end as f64 {
            return Some((s, clamped - s.start as f64));
        }
    }
    movie
        .scenes
        .last()
        .map(|s| (s, (s.end.saturating_sub(s.start)) as f64))
}

fn node_half_extents(node: &Node) -> Option<(f64, f64, [f64; 2])> {
    let pivot = node.pivot.unwrap_or([0.0, 0.0]);
    match &node.shape {
        Shape::Group {} => None,
        Shape::Circle(radius) => Some((*radius, *radius, pivot)),
        Shape::Rect(size) | Shape::Image { size, .. } | Shape::Mesh { size, .. } => {
            Some((size[0] * 0.5, size[1] * 0.5, pivot))
        }
        Shape::Text { value, size, .. } => {
            let tracking = node.typography.as_ref().map_or(0.0, |t| t.tracking);
            let leading = node
                .typography
                .as_ref()
                .and_then(|t| t.leading)
                .unwrap_or(1.2);
            let lines: Vec<&str> = value.lines().collect();
            let lc = lines.len().max(1) as f64;
            let mc = lines
                .iter()
                .map(|l| l.chars().count())
                .max()
                .unwrap_or(1)
                .max(1) as f64;
            let w = (mc * size * 0.56 + (mc - 1.0).max(0.0) * tracking).max(*size);
            let h = (lc * size * leading).max(*size);
            Some((w * 0.5, h * 0.5, pivot))
        }
    }
}

fn world_aabb(node: &Node, pose: &Pose) -> Option<[f64; 4]> {
    let (hw, hh, pivot) = node_half_extents(node)?;
    let corners = [
        [-hw - pivot[0], -hh - pivot[1]],
        [hw - pivot[0], -hh - pivot[1]],
        [hw - pivot[0], hh - pivot[1]],
        [-hw - pivot[0], hh - pivot[1]],
    ];
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for p in corners {
        let [x, y] = pose.map(p);
        min_x = min_x.min(x);
        min_y = min_y.min(y);
        max_x = max_x.max(x);
        max_y = max_y.max(y);
    }
    Some([
        min_x,
        min_y,
        (max_x - min_x).max(0.0),
        (max_y - min_y).max(0.0),
    ])
}

fn set_px(pm: &mut Pixmap, x: i32, y: i32, rgba: [u8; 4]) {
    if x < 0 || y < 0 || x >= pm.width() as i32 || y >= pm.height() as i32 {
        return;
    }
    let idx = 4 * (y as usize * pm.width() as usize + x as usize);
    let d = &mut pm.data_mut()[idx..idx + 4];
    let a = f32::from(rgba[3]) / 255.0;
    let inv = 1.0 - a;
    for c in 0..3 {
        let src = f32::from(rgba[c]) * a;
        let dst = f32::from(d[c]) * inv;
        d[c] = (src + dst).round().clamp(0.0, 255.0) as u8;
    }
    d[3] = 255;
}

fn draw_rect_outline(pm: &mut Pixmap, x0: i32, y0: i32, w: i32, h: i32, rgba: [u8; 4]) {
    if w <= 1 || h <= 1 {
        return;
    }
    let x1 = x0 + w - 1;
    let y1 = y0 + h - 1;
    for x in x0..=x1 {
        set_px(pm, x, y0, rgba);
        set_px(pm, x, y1, rgba);
    }
    for y in y0..=y1 {
        set_px(pm, x0, y, rgba);
        set_px(pm, x1, y, rgba);
    }
}

fn fill_rect(pm: &mut Pixmap, x0: i32, y0: i32, w: i32, h: i32, rgba: [u8; 4]) {
    for y in y0..(y0 + h) {
        for x in x0..(x0 + w) {
            set_px(pm, x, y, rgba);
        }
    }
}

fn draw_crosshair(pm: &mut Pixmap, cx: i32, cy: i32, r: i32, rgba: [u8; 4]) {
    for d in -r..=r {
        set_px(pm, cx + d, cy, rgba);
        set_px(pm, cx, cy + d, rgba);
    }
}

fn glyph_3x5(ch: char) -> [u8; 5] {
    match ch {
        '0' => [0b111, 0b101, 0b101, 0b101, 0b111],
        '1' => [0b010, 0b110, 0b010, 0b010, 0b111],
        '2' => [0b111, 0b001, 0b111, 0b100, 0b111],
        '3' => [0b111, 0b001, 0b111, 0b001, 0b111],
        '4' => [0b101, 0b101, 0b111, 0b001, 0b001],
        '5' => [0b111, 0b100, 0b111, 0b001, 0b111],
        '6' => [0b111, 0b100, 0b111, 0b101, 0b111],
        '7' => [0b111, 0b001, 0b010, 0b010, 0b010],
        '8' => [0b111, 0b101, 0b111, 0b101, 0b111],
        '9' => [0b111, 0b101, 0b111, 0b001, 0b111],
        '.' => [0b000, 0b000, 0b000, 0b000, 0b010],
        's' | 'S' => [0b111, 0b100, 0b111, 0b001, 0b111],
        '#' => [0b010, 0b111, 0b010, 0b111, 0b010],
        ':' => [0b000, 0b010, 0b000, 0b010, 0b000],
        '-' => [0b000, 0b000, 0b111, 0b000, 0b000],
        _ => [0b000, 0b000, 0b000, 0b000, 0b000],
    }
}

fn draw_badge(pm: &mut Pixmap, x0: i32, y0: i32, label: &str) {
    let scale = 2i32;
    let cw = 4 * scale;
    let pad = 4;
    let bw = (label.len() as i32) * cw + pad * 2;
    let bh = 5 * scale + pad * 2;
    fill_rect(pm, x0, y0, bw, bh, [10, 14, 24, 210]);
    draw_rect_outline(pm, x0, y0, bw, bh, [255, 224, 150, 200]);
    for (ci, ch) in label.chars().enumerate() {
        let rows = glyph_3x5(ch);
        let gx = x0 + pad + (ci as i32) * cw;
        for (ry, &bits) in rows.iter().enumerate() {
            for rx in 0..3 {
                if (bits >> (2 - rx)) & 1 != 0 {
                    fill_rect(
                        pm,
                        gx + rx * scale,
                        y0 + pad + (ry as i32) * scale,
                        scale,
                        scale,
                        [255, 242, 204, 255],
                    );
                }
            }
        }
    }
}

fn draw_overlay(tile: &mut Pixmap, movie: &Movie, tick: f64) {
    let [tw, th] = [tile.width() as f64, tile.height() as f64];
    let [cw, ch] = [f64::from(movie.size[0]), f64::from(movie.size[1])];
    let sx = tw / cw.max(1.0);
    let sy = th / ch.max(1.0);

    // 5% title-safe margin guide
    let mx = (tw * 0.05).round() as i32;
    let my = (th * 0.05).round() as i32;
    draw_rect_outline(
        tile,
        mx,
        my,
        tile.width() as i32 - mx * 2,
        tile.height() as i32 - my * 2,
        [255, 210, 110, 110],
    );

    let Some((scene, local)) = active_scene(movie, tick) else {
        return;
    };
    let Ok(poses) = scene.poses_with_fps(local, movie.fps) else {
        return;
    };
    let mask_sources: BTreeSet<&str> = scene
        .nodes
        .iter()
        .filter_map(|n| n.mask.as_deref())
        .collect();
    let canvas_area = cw * ch;

    for (i, n) in scene.nodes.iter().enumerate() {
        let p = &poses[i];
        let active = n
            .span
            .as_ref()
            .is_none_or(|s| local >= s.start as f64 && local < s.end as f64);
        if !active || p.opacity <= 0.01 || mask_sources.contains(n.id.as_str()) {
            continue;
        }
        if let Some([bx, by, bw, bh]) = world_aabb(n, p) {
            // Skip full-bleed background fills so foreground subjects stand out clearly.
            if bw * bh < canvas_area * 0.85 {
                let color = match n.shape {
                    Shape::Text { .. } => [120, 255, 160, 220],
                    _ => [56, 232, 255, 200],
                };
                draw_rect_outline(
                    tile,
                    (bx * sx).round() as i32,
                    (by * sy).round() as i32,
                    (bw * sx).round().max(2.0) as i32,
                    (bh * sy).round().max(2.0) as i32,
                    color,
                );
            }
        }
        if n.composite || n.pivot.is_some() {
            draw_crosshair(
                tile,
                (p.joint[0] * sx).round() as i32,
                (p.joint[1] * sy).round() as i32,
                4,
                [255, 79, 216, 230],
            );
        }
    }
}

/// Render a multi-frame contact sheet PNG grid with timestamp badges and optional debug overlays.
pub fn render_contact_sheet(
    movie: &Movie,
    assets: &Assets,
    opts: &SheetOptions,
) -> Result<ContactSheet> {
    let [tw, th] = opts.tile_size;
    ensure!(
        (64..=1280).contains(&tw) && (36..=720).contains(&th),
        "tile size must be within 64x36..=1280x720"
    );
    let dur_sec = movie.duration as f64 / TICKS;
    let times: Vec<f64> = if !opts.times.is_empty() {
        ensure!(opts.times.len() <= 24, "maximum 24 contact-sheet panels");
        opts.times
            .iter()
            .map(|&t| t.clamp(0.0, (dur_sec - 0.001).max(0.0)))
            .collect()
    } else {
        let count = opts.samples.clamp(1, 24);
        let max_t = (dur_sec - 0.001).max(0.0);
        if count == 1 {
            vec![max_t * 0.5]
        } else {
            (0..count)
                .map(|i| max_t * (i as f64) / ((count - 1) as f64))
                .collect()
        }
    };

    let cols = opts.cols.clamp(1, times.len().max(1));
    let rows = times.len().div_ceil(cols);
    let gutter = 12u32;
    let out_w = cols as u32 * tw + (cols as u32 + 1) * gutter;
    let out_h = rows as u32 * th + (rows as u32 + 1) * gutter;
    ensure!(
        out_w <= 4096 && out_h <= 4096,
        "contact sheet exceeds 4096x4096"
    );

    let mut sheet = Pixmap::new(out_w, out_h).context("allocate contact sheet")?;
    sheet.fill(Color::from_rgba8(14, 18, 28, 255));
    let mut cache = Cache::default();
    let mut panels = Vec::with_capacity(times.len());

    for (idx, &t_sec) in times.iter().enumerate() {
        let tick = (t_sec * TICKS).min(movie.duration.saturating_sub(1) as f64);
        let mut tile = render_cached(movie, assets, tick, [tw, th], &mut cache)?;
        if opts.overlay {
            draw_overlay(&mut tile, movie, tick);
        }
        let label = format!("#{} {:.2}s", idx + 1, t_sec);
        draw_badge(&mut tile, 6, 6, &label);

        let col = (idx % cols) as u32;
        let row = (idx / cols) as u32;
        let ox = gutter + col * (tw + gutter);
        let oy = gutter + row * (th + gutter);

        // Copy tile into contact sheet buffer
        let dst_w = out_w as usize;
        let src_w = tw as usize;
        let dst_data = sheet.data_mut();
        let src_data = tile.data();
        for y in 0..(th as usize) {
            let dst_off = 4 * ((oy as usize + y) * dst_w + ox as usize);
            let src_off = 4 * (y * src_w);
            dst_data[dst_off..dst_off + 4 * src_w]
                .copy_from_slice(&src_data[src_off..src_off + 4 * src_w]);
        }
        draw_rect_outline(
            &mut sheet,
            ox as i32 - 1,
            oy as i32 - 1,
            tw as i32 + 2,
            th as i32 + 2,
            [68, 82, 114, 255],
        );

        let scene_id = active_scene(movie, tick)
            .map(|(s, _)| s.id.clone())
            .unwrap_or_default();
        panels.push(SheetPanel {
            index: idx + 1,
            time_sec: (t_sec * 1000.0).round() / 1000.0,
            scene_id,
            rect: [ox, oy, tw, th],
        });
    }

    Ok(ContactSheet {
        pixmap: sheet,
        panels,
    })
}
