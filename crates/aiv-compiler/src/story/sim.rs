//! Phase B — Built-in Deterministic Cloth / Hair & Anime Fluid / Particle FX Simulator.
//!
//! Runs strictly at authoring/compile time and bakes crisp, anime cel-shaded
//! RGBA frames into lossless `.aivcel` assets embedded inside `.aiv`. Playback
//! stays 100% O(1) seekable, inert, offline, and deterministic.
use anyhow::{Context, Result, bail, ensure};
use serde::Deserialize;
use std::f64::consts::TAU;
use tiny_skia::{FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Stroke, Transform};

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClothSim {
    pub id: String,
    #[serde(default = "default_cloth_size")]
    pub size: [u32; 2],
    #[serde(default = "default_sim_fps")]
    pub fps: u32,
    #[serde(default = "default_sim_duration")]
    pub duration: f64,
    #[serde(default = "default_true", rename = "loop")]
    pub looping: bool,
    #[serde(default = "default_cloth_color")]
    pub color: String,
    #[serde(rename = "shadeColor")]
    pub shade_color: Option<String>,
    #[serde(default = "default_ink_color", rename = "outlineColor")]
    pub outline_color: String,
    #[serde(default = "default_outline_width", rename = "outlineWidth")]
    pub outline_width: f64,
    pub width: Option<f64>,
    pub length: Option<f64>,
    #[serde(default = "default_cols")]
    pub cols: usize,
    #[serde(default = "default_rows")]
    pub rows: usize,
    #[serde(default = "default_wind")]
    pub wind: [f64; 2],
    #[serde(default = "default_gust")]
    pub gust: f64,
    #[serde(default = "default_gravity")]
    pub gravity: f64,
    #[serde(default = "default_stiffness")]
    pub stiffness: f64,
    #[serde(default = "default_seed")]
    pub seed: u64,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FluidFxSim {
    pub id: String,
    /// `fire` | `smoke` | `water-splash` | `haki-aura` | `speed-lines` | `slash-smear`
    pub kind: String,
    #[serde(default = "default_fx_size")]
    pub size: [u32; 2],
    #[serde(default = "default_sim_fps")]
    pub fps: u32,
    #[serde(default = "default_sim_duration")]
    pub duration: f64,
    #[serde(default = "default_true", rename = "loop")]
    pub looping: bool,
    pub color: Option<String>,
    #[serde(rename = "coreColor")]
    pub core_color: Option<String>,
    #[serde(rename = "outlineColor")]
    pub outline_color: Option<String>,
    #[serde(default = "default_one")]
    pub intensity: f64,
    #[serde(default)]
    pub wind: [f64; 2],
    #[serde(default = "default_seed")]
    pub seed: u64,
}

fn default_cloth_size() -> [u32; 2] {
    [320, 320]
}
fn default_fx_size() -> [u32; 2] {
    [360, 280]
}
fn default_sim_fps() -> u32 {
    12
}
fn default_sim_duration() -> f64 {
    2.0
}
fn default_true() -> bool {
    true
}
fn default_cloth_color() -> String {
    "#C92A2A".into()
}
fn default_ink_color() -> String {
    "#140E1A".into()
}
fn default_outline_width() -> f64 {
    3.0
}
fn default_cols() -> usize {
    6
}
fn default_rows() -> usize {
    9
}
fn default_wind() -> [f64; 2] {
    [220.0, -20.0]
}
fn default_gust() -> f64 {
    110.0
}
fn default_gravity() -> f64 {
    360.0
}
fn default_stiffness() -> f64 {
    0.88
}
fn default_one() -> f64 {
    1.0
}
fn default_seed() -> u64 {
    42
}

struct Rng(u64);
impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed.wrapping_add(0x9e37_79b9_7f4a_7c15))
    }
    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    fn f64(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / ((1u64 << 53) as f64)
    }
    fn signed(&mut self) -> f64 {
        self.f64() * 2.0 - 1.0
    }
}

fn parse_rgb(hex: &str) -> Result<[u8; 3]> {
    let s = hex.trim();
    ensure!(
        s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|b| b.is_ascii_hexdigit()),
        "expected #RRGGBB color, got '{hex}'"
    );
    Ok([
        u8::from_str_radix(&s[1..3], 16)?,
        u8::from_str_radix(&s[3..5], 16)?,
        u8::from_str_radix(&s[5..7], 16)?,
    ])
}

fn darken([r, g, b]: [u8; 3], factor: f64) -> [u8; 3] {
    [
        (f64::from(r) * factor).round().clamp(0.0, 255.0) as u8,
        (f64::from(g) * factor).round().clamp(0.0, 255.0) as u8,
        (f64::from(b) * factor).round().clamp(0.0, 255.0) as u8,
    ]
}

fn validate_sim_common(size: [u32; 2], fps: u32, duration: f64) -> Result<usize> {
    ensure!(
        (32..=1024).contains(&size[0]) && (32..=1024).contains(&size[1]),
        "simulation size must be 32..=1024"
    );
    ensure!((4..=30).contains(&fps), "simulation fps must be 4..=30");
    ensure!(
        duration.is_finite() && (0.25..=12.0).contains(&duration),
        "simulation duration must be 0.25..=12.0 seconds"
    );
    let frames = (duration * f64::from(fps)).round().clamp(2.0, 180.0) as usize;
    Ok(frames)
}

/// Run a deterministic 2D Verlet spring-grid cloth/cape/hair simulation and bake to `.aivcel`.
pub fn bake_cloth(cfg: &ClothSim) -> Result<Vec<u8>> {
    let frames = validate_sim_common(cfg.size, cfg.fps, cfg.duration)?;
    ensure!(
        (2..=16).contains(&cfg.cols) && (3..=20).contains(&cfg.rows),
        "cloth cols must be 2..=16 and rows 3..=20"
    );
    let base_rgb = parse_rgb(&cfg.color)?;
    let shade_rgb = match &cfg.shade_color {
        Some(s) => parse_rgb(s)?,
        None => darken(base_rgb, 0.58),
    };
    let ink_rgb = parse_rgb(&cfg.outline_color)?;
    let [w, h] = cfg.size;
    let cloth_w = cfg
        .width
        .unwrap_or(f64::from(w) * 0.34)
        .clamp(16.0, f64::from(w) * 0.8);
    let cloth_h = cfg
        .length
        .unwrap_or(f64::from(h) * 0.58)
        .clamp(24.0, f64::from(h) * 0.85);
    let cols = cfg.cols;
    let rows = cfg.rows;
    let dx = cloth_w / (cols - 1) as f64;
    let dy = cloth_h / (rows - 1) as f64;
    let diag = dx.hypot(dy);
    // Anchor top edge near upper-left-center when blowing right, or centered.
    let anchor_x = if cfg.wind[0] >= 0.0 {
        f64::from(w) * 0.24
    } else {
        f64::from(w) * 0.76 - cloth_w
    };
    let anchor_y = f64::from(h) * 0.14;

    let count = cols * rows;
    let mut pos = vec![[0.0; 2]; count];
    let mut prev = vec![[0.0; 2]; count];
    for r in 0..rows {
        for c in 0..cols {
            let i = r * cols + c;
            let p = [anchor_x + c as f64 * dx, anchor_y + r as f64 * dy];
            pos[i] = p;
            prev[i] = p;
        }
    }

    let dt = 1.0 / (f64::from(cfg.fps) * 4.0);
    let damp = 0.985;
    let iters = (cfg.stiffness.clamp(0.2, 1.0) * 6.0).round() as usize;
    let phase_off = (cfg.seed % 1000) as f64 * 0.017;

    let step_sim = |t: f64, pos: &mut [[f64; 2]], prev: &mut [[f64; 2]]| {
        for r in 1..rows {
            for c in 0..cols {
                let i = r * cols + c;
                let vx = (pos[i][0] - prev[i][0]) * damp;
                let vy = (pos[i][1] - prev[i][1]) * damp;
                prev[i] = pos[i];
                let wave = (t * TAU / cfg.duration.max(0.5) * 2.0
                    + r as f64 * 0.65
                    + c as f64 * 0.4
                    + phase_off)
                    .sin();
                let flutter = (t * TAU / cfg.duration.max(0.5) * 3.0 - r as f64 * 0.9
                    + phase_off * 1.7)
                    .cos();
                let fx = cfg.wind[0] + cfg.gust * (0.65 * wave + 0.35 * flutter);
                let fy = cfg.gravity + cfg.wind[1] + cfg.gust * 0.35 * flutter;
                pos[i][0] += vx + fx * dt * dt;
                pos[i][1] += vy + fy * dt * dt;
            }
        }
        for _ in 0..iters.max(2) {
            // Structural horizontal & vertical constraints
            for r in 0..rows {
                for c in 0..cols {
                    let i = r * cols + c;
                    if c + 1 < cols {
                        satisfy(pos, i, i + 1, dx, r == 0, r == 0);
                    }
                    if r + 1 < rows {
                        satisfy(pos, i, i + cols, dy, r == 0, false);
                    }
                    if r + 1 < rows && c + 1 < cols {
                        satisfy(pos, i, i + cols + 1, diag, r == 0, false);
                    }
                }
            }
        }
    };

    // Warm-up 1 full period so looping cape starts already billowing in wind!
    let warmup_steps = frames * 4;
    for s in 0..warmup_steps {
        step_sim(s as f64 * dt, &mut pos, &mut prev);
    }

    let mut png_frames = Vec::with_capacity(frames);
    let mut base_paint = Paint::default();
    base_paint.set_color_rgba8(base_rgb[0], base_rgb[1], base_rgb[2], 255);
    base_paint.anti_alias = true;
    let mut shade_paint = Paint::default();
    shade_paint.set_color_rgba8(shade_rgb[0], shade_rgb[1], shade_rgb[2], 255);
    shade_paint.anti_alias = true;
    let mut ink_paint = Paint::default();
    ink_paint.set_color_rgba8(ink_rgb[0], ink_rgb[1], ink_rgb[2], 255);
    ink_paint.anti_alias = true;
    let stroke = Stroke {
        width: cfg.outline_width.clamp(0.5, 12.0) as f32,
        line_join: LineJoin::Round,
        line_cap: LineCap::Round,
        ..Default::default()
    };

    for f in 0..frames {
        for sub in 0..4 {
            step_sim(
                ((warmup_steps + f * 4 + sub) as f64) * dt,
                &mut pos,
                &mut prev,
            );
        }
        let mut pix = Pixmap::new(w, h).context("cloth pixmap")?;
        // Fill quads with crisp 2-tone cel fold shading based on horizontal wave curvature.
        for r in 0..rows - 1 {
            for c in 0..cols - 1 {
                let p00 = pos[r * cols + c];
                let p10 = pos[r * cols + c + 1];
                let p11 = pos[(r + 1) * cols + c + 1];
                let p01 = pos[(r + 1) * cols + c];
                let slope = (p11[0] - p00[0]) - (p10[0] - p01[0]);
                let in_fold = slope < -2.0 || r >= rows - 2 && c % 2 == 1;
                let mut pb = PathBuilder::new();
                pb.move_to(p00[0] as f32, p00[1] as f32);
                pb.line_to(p10[0] as f32, p10[1] as f32);
                pb.line_to(p11[0] as f32, p11[1] as f32);
                pb.line_to(p01[0] as f32, p01[1] as f32);
                pb.close();
                if let Some(path) = pb.finish() {
                    pix.fill_path(
                        &path,
                        if in_fold { &shade_paint } else { &base_paint },
                        FillRule::Winding,
                        Transform::identity(),
                        None,
                    );
                }
            }
        }
        // Crisp outer ink perimeter of the cloth mesh.
        if cfg.outline_width > 0.0 {
            let mut pb = PathBuilder::new();
            pb.move_to(pos[0][0] as f32, pos[0][1] as f32);
            for p in &pos[1..cols] {
                pb.line_to(p[0] as f32, p[1] as f32);
            }
            for r in 1..rows {
                let p = pos[r * cols + (cols - 1)];
                pb.line_to(p[0] as f32, p[1] as f32);
            }
            for c in (0..cols - 1).rev() {
                let p = pos[(rows - 1) * cols + c];
                pb.line_to(p[0] as f32, p[1] as f32);
            }
            for r in (0..rows - 1).rev() {
                let p = pos[r * cols];
                pb.line_to(p[0] as f32, p[1] as f32);
            }
            pb.close();
            if let Some(path) = pb.finish() {
                pix.stroke_path(&path, &ink_paint, &stroke, Transform::identity(), None);
            }
        }
        png_frames.push(pix.encode_png()?);
    }

    let refs: Vec<&[u8]> = png_frames.iter().map(Vec::as_slice).collect();
    aiv_assets::cel::encode_frames_mixed(&refs, cfg.size, [cfg.fps, 1], cfg.looping)
}

fn satisfy(pos: &mut [[f64; 2]], a: usize, b: usize, rest: f64, pin_a: bool, pin_b: bool) {
    let dx = pos[b][0] - pos[a][0];
    let dy = pos[b][1] - pos[a][1];
    let d = dx.hypot(dy).max(1e-6);
    let diff = (d - rest) / d;
    match (pin_a, pin_b) {
        (true, true) => {}
        (true, false) => {
            pos[b][0] -= dx * diff;
            pos[b][1] -= dy * diff;
        }
        (false, true) => {
            pos[a][0] += dx * diff;
            pos[a][1] += dy * diff;
        }
        (false, false) => {
            pos[a][0] += dx * diff * 0.5;
            pos[a][1] += dy * diff * 0.5;
            pos[b][0] -= dx * diff * 0.5;
            pos[b][1] -= dy * diff * 0.5;
        }
    }
}

/// Bake deterministic anime fluid / metaball / Haki / speed-line / slash-smear FX into `.aivcel`.
pub fn bake_fluid_fx(cfg: &FluidFxSim) -> Result<Vec<u8>> {
    let frames = validate_sim_common(cfg.size, cfg.fps, cfg.duration)?;
    let kind = cfg.kind.trim().to_ascii_lowercase();
    let [w, h] = cfg.size;
    let intensity = cfg.intensity.clamp(0.2, 3.0);

    let (def_col, def_core, def_ink) = match kind.as_str() {
        "fire" => ("#FF6B1A", "#FFF1A8", "#3B0D0C"),
        "smoke" => ("#CBD5E1", "#F8FAFC", "#334155"),
        "water-splash" | "water" | "splash" => ("#38BDF8", "#F0F9FF", "#0C4A6E"),
        "haki-aura" | "haki" | "aura" => ("#DC2626", "#14081A", "#FF5C7A"),
        "speed-lines" | "speedlines" => ("#FFFFFF", "#E2E8F0", "#0F172A"),
        "slash-smear" | "slash" => ("#38BDF8", "#FFFFFF", "#0EA5E9"),
        other => bail!(
            "unknown fluidFx kind '{other}'. Use fire, smoke, water-splash, haki-aura, speed-lines, or slash-smear"
        ),
    };
    let mid_rgb = parse_rgb(cfg.color.as_deref().unwrap_or(def_col))?;
    let core_rgb = parse_rgb(cfg.core_color.as_deref().unwrap_or(def_core))?;
    let ink_rgb = parse_rgb(cfg.outline_color.as_deref().unwrap_or(def_ink))?;

    let mut png_frames = Vec::with_capacity(frames);
    let mut rng = Rng::new(cfg.seed);

    match kind.as_str() {
        "fire" | "smoke" | "water-splash" | "water" | "splash" => {
            // Seeded particle set with cyclic lifetimes so looping is seamless!
            let count = (28.0 * intensity).round().clamp(14.0, 64.0) as usize;
            struct Blob {
                phase: f64,
                x0: f64,
                y0: f64,
                vx: f64,
                vy: f64,
                rad: f64,
                swirl: f64,
            }
            let mut blobs = Vec::with_capacity(count);
            for _ in 0..count {
                let (x0, y0, vx, vy, rad) = match kind.as_str() {
                    "fire" => (
                        0.5 + rng.signed() * 0.14,
                        0.82 + rng.signed() * 0.05,
                        rng.signed() * 0.12 + cfg.wind[0] * 0.0008,
                        -(0.45 + rng.f64() * 0.45),
                        0.09 + rng.f64() * 0.08,
                    ),
                    "smoke" => (
                        0.5 + rng.signed() * 0.18,
                        0.78 + rng.signed() * 0.08,
                        rng.signed() * 0.16 + cfg.wind[0] * 0.001,
                        -(0.30 + rng.f64() * 0.30),
                        0.10 + rng.f64() * 0.09,
                    ),
                    _ => (
                        0.5 + rng.signed() * 0.10,
                        0.78,
                        rng.signed() * 0.48 + cfg.wind[0] * 0.0006,
                        -(0.68 + rng.f64() * 0.45),
                        0.065 + rng.f64() * 0.06,
                    ),
                };
                blobs.push(Blob {
                    phase: rng.f64(),
                    x0,
                    y0,
                    vx,
                    vy,
                    rad,
                    swirl: rng.signed() * 0.06,
                });
            }
            // Evaluate crisp 3-band metaball scalar field on a fast 1/2-res grid upscaled cleanly or native res up to 360px.
            let step = if w.max(h) > 420 { 2usize } else { 1usize };
            let gw = (w as usize).div_ceil(step);
            let gh = (h as usize).div_ceil(step);
            let min_dim = f64::from(w.min(h));
            for f in 0..frames {
                let norm_t = f as f64 / frames as f64;
                let mut active: Vec<(f64, f64, f64)> = Vec::with_capacity(count);
                for b in &blobs {
                    let age = if cfg.looping {
                        (norm_t + b.phase) % 1.0
                    } else {
                        (norm_t * 1.15 - b.phase * 0.25).clamp(0.0, 1.0)
                    };
                    let grav = if matches!(kind.as_str(), "water-splash" | "water" | "splash") {
                        1.25 * age * age
                    } else {
                        0.0
                    };
                    let cx = (b.x0 + b.vx * age + (age * TAU * 1.5).sin() * b.swirl) * f64::from(w);
                    let cy = (b.y0 + b.vy * age + grav) * f64::from(h);
                    let env = match kind.as_str() {
                        "smoke" => (age * 3.0).min(1.0) * (1.0 - age * 0.65) * (0.7 + age * 0.8),
                        _ => (age * 5.0).min(1.0) * (1.0 - age).powf(0.65),
                    };
                    let r = (b.rad * min_dim * env).max(2.0);
                    active.push((cx, cy, r * r));
                }
                let mut pix = Pixmap::new(w, h).context("fluid pixmap")?;
                let data = pix.data_mut();
                for gy in 0..gh {
                    let y = (gy * step) as f64 + 0.5;
                    for gx in 0..gw {
                        let x = (gx * step) as f64 + 0.5;
                        let mut field = 0.0;
                        for &(bx, by, r2) in &active {
                            let dx = x - bx;
                            let dy = y - by;
                            let d2 = dx * dx + dy * dy + 8.0;
                            if d2 < r2 * 9.0 {
                                field += r2 / d2;
                            }
                        }
                        let px_rgba = if field >= 1.95 {
                            [core_rgb[0], core_rgb[1], core_rgb[2], 245]
                        } else if field >= 1.05 {
                            [mid_rgb[0], mid_rgb[1], mid_rgb[2], 235]
                        } else if field >= 0.82 {
                            [ink_rgb[0], ink_rgb[1], ink_rgb[2], 250]
                        } else {
                            continue;
                        };
                        for dy in 0..step {
                            let py = gy * step + dy;
                            if py >= h as usize {
                                continue;
                            }
                            for dx in 0..step {
                                let px = gx * step + dx;
                                if px >= w as usize {
                                    continue;
                                }
                                let off = (py * w as usize + px) * 4;
                                let a = f32::from(px_rgba[3]) / 255.0;
                                data[off] = (f32::from(px_rgba[0]) * a).round() as u8;
                                data[off + 1] = (f32::from(px_rgba[1]) * a).round() as u8;
                                data[off + 2] = (f32::from(px_rgba[2]) * a).round() as u8;
                                data[off + 3] = px_rgba[3];
                            }
                        }
                    }
                }
                png_frames.push(pix.encode_png()?);
            }
        }
        "haki-aura" | "haki" | "aura" => {
            let cx = w as f32 * 0.5;
            let cy = h as f32 * 0.5;
            let max_r = (w.min(h) as f32) * 0.45;
            let bolts = (10.0 * intensity).round().clamp(6.0, 24.0) as usize;
            for f in 0..frames {
                let mut pix = Pixmap::new(w, h).context("haki pixmap")?;
                let mut frng = Rng::new(cfg.seed.wrapping_add((f as u64 + 1) * 7919));
                // Pulsing dark-core shock ring
                let pulse =
                    ((f as f32 / frames as f32) * std::f32::consts::TAU).sin() * 0.12 + 0.72;
                let mut outer_paint = Paint::default();
                outer_paint.set_color_rgba8(mid_rgb[0], mid_rgb[1], mid_rgb[2], 220);
                outer_paint.anti_alias = true;
                let mut core_paint = Paint::default();
                core_paint.set_color_rgba8(core_rgb[0], core_rgb[1], core_rgb[2], 240);
                core_paint.anti_alias = true;
                if let Some(ring) = PathBuilder::from_circle(cx, cy, max_r * pulse) {
                    pix.stroke_path(
                        &ring,
                        &outer_paint,
                        &Stroke {
                            width: (8.0 * intensity as f32).clamp(3.0, 18.0),
                            ..Default::default()
                        },
                        Transform::identity(),
                        None,
                    );
                }
                // Crackling jagged Conqueror-Haki lightning bolts
                for b in 0..bolts {
                    let base_a = (b as f64 / bolts as f64) * TAU + frng.signed() * 0.25;
                    let mut pb = PathBuilder::new();
                    let r0 = max_r * (0.22 + frng.f64() as f32 * 0.15);
                    pb.move_to(cx + r0 * base_a.cos() as f32, cy + r0 * base_a.sin() as f32);
                    let segs = 6;
                    for s in 1..=segs {
                        let frac = s as f32 / segs as f32;
                        let r = r0 + (max_r - r0) * frac;
                        let ang = base_a + frng.signed() * 0.26 * f64::from(frac);
                        pb.line_to(cx + r * ang.cos() as f32, cy + r * ang.sin() as f32);
                    }
                    if let Some(path) = pb.finish() {
                        pix.stroke_path(
                            &path,
                            &outer_paint,
                            &Stroke {
                                width: 6.5,
                                line_join: LineJoin::Miter,
                                line_cap: LineCap::Round,
                                ..Default::default()
                            },
                            Transform::identity(),
                            None,
                        );
                        pix.stroke_path(
                            &path,
                            &core_paint,
                            &Stroke {
                                width: 2.8,
                                line_join: LineJoin::Miter,
                                line_cap: LineCap::Round,
                                ..Default::default()
                            },
                            Transform::identity(),
                            None,
                        );
                    }
                }
                png_frames.push(pix.encode_png()?);
            }
        }
        "speed-lines" | "speedlines" => {
            let cx = w as f32 * 0.5;
            let cy = h as f32 * 0.5;
            let outer = (w as f32).hypot(h as f32) * 0.6;
            let rays = (48.0 * intensity).round().clamp(24.0, 96.0) as usize;
            let mut p_main = Paint::default();
            p_main.set_color_rgba8(mid_rgb[0], mid_rgb[1], mid_rgb[2], 235);
            p_main.anti_alias = true;
            let mut p_ink = Paint::default();
            p_ink.set_color_rgba8(ink_rgb[0], ink_rgb[1], ink_rgb[2], 200);
            p_ink.anti_alias = true;
            for f in 0..frames {
                let mut pix = Pixmap::new(w, h).context("speedlines pixmap")?;
                let mut frng = Rng::new(cfg.seed.wrapping_add((f as u64 + 1) * 3571));
                for r in 0..rays {
                    let ang = (r as f64 / rays as f64) * TAU + frng.signed() * 0.04;
                    let inner = outer * (0.28 + frng.f64() as f32 * 0.30);
                    let spread = 0.010 + frng.f64() as f32 * 0.018;
                    let mut pb = PathBuilder::new();
                    pb.move_to(cx + inner * ang.cos() as f32, cy + inner * ang.sin() as f32);
                    pb.line_to(
                        cx + outer * (ang - f64::from(spread)).cos() as f32,
                        cy + outer * (ang - f64::from(spread)).sin() as f32,
                    );
                    pb.line_to(
                        cx + outer * (ang + f64::from(spread)).cos() as f32,
                        cy + outer * (ang + f64::from(spread)).sin() as f32,
                    );
                    pb.close();
                    if let Some(path) = pb.finish() {
                        pix.fill_path(
                            &path,
                            if r % 3 == 0 { &p_ink } else { &p_main },
                            FillRule::Winding,
                            Transform::identity(),
                            None,
                        );
                    }
                }
                png_frames.push(pix.encode_png()?);
            }
        }
        _ => {
            // "slash-smear" sweeping anime sword crescent smear
            let cx = w as f32 * 0.5;
            let cy = h as f32 * 0.55;
            let radius = (w.min(h) as f32) * 0.42;
            let mut p_mid = Paint::default();
            p_mid.set_color_rgba8(mid_rgb[0], mid_rgb[1], mid_rgb[2], 230);
            p_mid.anti_alias = true;
            let mut p_core = Paint::default();
            p_core.set_color_rgba8(core_rgb[0], core_rgb[1], core_rgb[2], 255);
            p_core.anti_alias = true;
            for f in 0..frames {
                let mut pix = Pixmap::new(w, h).context("slash pixmap")?;
                let u = f as f32 / (frames.saturating_sub(1).max(1)) as f32;
                let head = -2.4 + u * 3.1;
                let tail = (head - 1.35 * (1.0 - (u - 0.5).abs() * 1.4).max(0.25)).max(-2.5);
                let steps = 16;
                let mut pb = PathBuilder::new();
                for i in 0..=steps {
                    let t = i as f32 / steps as f32;
                    let a = tail + (head - tail) * t;
                    let r_out = radius * (1.0 + 0.14 * (t * std::f32::consts::PI).sin());
                    let x = cx + r_out * a.cos();
                    let y = cy + r_out * 0.72 * a.sin();
                    if i == 0 {
                        pb.move_to(x, y);
                    } else {
                        pb.line_to(x, y);
                    }
                }
                for i in (0..=steps).rev() {
                    let t = i as f32 / steps as f32;
                    let a = tail + (head - tail) * t;
                    let thick = 0.32 * (t * std::f32::consts::PI).sin() * intensity as f32;
                    let r_in = radius * (1.0 - thick.clamp(0.04, 0.55));
                    pb.line_to(cx + r_in * a.cos(), cy + r_in * 0.72 * a.sin());
                }
                pb.close();
                if let Some(path) = pb.finish() {
                    pix.fill_path(
                        &path,
                        &p_mid,
                        FillRule::Winding,
                        Transform::identity(),
                        None,
                    );
                    pix.stroke_path(
                        &path,
                        &p_core,
                        &Stroke {
                            width: 3.5,
                            ..Default::default()
                        },
                        Transform::identity(),
                        None,
                    );
                }
                png_frames.push(pix.encode_png()?);
            }
        }
    }

    let refs: Vec<&[u8]> = png_frames.iter().map(Vec::as_slice).collect();
    aiv_assets::cel::encode_frames_mixed(&refs, cfg.size, [cfg.fps, 1], cfg.looping)
}
