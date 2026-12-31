//! Real-time 2D cinema compositing effects: separable Gaussian-approximated blur,
//! alpha-locked directional rim light & cel shading, silhouette outline, tint, and bloom/glow.
use super::{linear, linear_u8, srgb};
use aiv_ir::Fx;
use tiny_skia::Pixmap;

fn parse_hex(s: &str) -> [u8; 3] {
    let v = u32::from_str_radix(s.trim_start_matches('#'), 16).unwrap_or(0);
    [(v >> 16) as u8, (v >> 8) as u8, v as u8]
}

fn alpha_box_pass(src: &[u8], dst: &mut [u8], width: usize, radius: usize) {
    let height = src.len() / width;
    let divisor = (2 * radius + 1) as u32;
    for (y, row) in src.chunks_exact(width).enumerate() {
        let mut sum: u32 = row.iter().take(radius).map(|&v| u32::from(v)).sum();
        for x in 0..width {
            if let Some(&v) = row.get(x + radius) {
                sum += u32::from(v);
            }
            if x > radius {
                sum -= u32::from(row[x - radius - 1]);
            }
            dst[x * height + y] = ((sum + divisor / 2) / divisor) as u8;
        }
    }
}

fn blur_alpha(alpha: &mut [u8], width: usize, height: usize, radius: usize) {
    if radius == 0 || width == 0 || height == 0 {
        return;
    }
    let mut scratch = vec![0u8; alpha.len()];
    let r1 = radius.div_ceil(2);
    let r2 = (radius / 2).max(1);
    for r in [r1, r2] {
        alpha_box_pass(alpha, &mut scratch, width, r);
        alpha_box_pass(&scratch, alpha, height, r);
    }
}

fn rgba_box_pass(src: &[u8], dst: &mut [u8], width: usize, radius: usize) {
    let height = src.len() / (4 * width);
    let divisor = (2 * radius + 1) as u32;
    let last = width - 1;
    for (y, row) in src.chunks_exact(4 * width).enumerate() {
        let first_px = &row[0..4];
        let last_px = &row[4 * last..4 * last + 4];
        let mut sum = [0u32; 4];
        for c in 0..4 {
            sum[c] = u32::from(first_px[c]) * (radius as u32 + 1);
        }
        for k in 1..=radius {
            let idx = 4 * k.min(last);
            for c in 0..4 {
                sum[c] += u32::from(row[idx + c]);
            }
        }
        for x in 0..width {
            let out_idx = 4 * (x * height + y);
            for c in 0..4 {
                dst[out_idx + c] = ((sum[c] + divisor / 2) / divisor) as u8;
            }
            let add_x = x + radius + 1;
            let add_px = if add_x <= last {
                &row[4 * add_x..4 * add_x + 4]
            } else {
                last_px
            };
            let sub_px = if x >= radius {
                &row[4 * (x - radius)..4 * (x - radius) + 4]
            } else {
                first_px
            };
            for c in 0..4 {
                sum[c] = sum[c] + u32::from(add_px[c]) - u32::from(sub_px[c]);
            }
        }
    }
}

/// Three-pass separable premultiplied RGBA blur (smooth Gaussian approximation).
pub(super) fn blur_rgba(data: &mut [u8], width: usize, height: usize, radius: usize) {
    if radius == 0 || width == 0 || height == 0 {
        return;
    }
    let mut scratch = vec![0u8; data.len()];
    let r1 = (radius as f32 * 0.55).round().max(1.0) as usize;
    let r2 = (radius as f32 * 0.45).round().max(1.0) as usize;
    let r3 = (radius as f32 * 0.35).round().max(1.0) as usize;
    for r in [r1, r2, r3] {
        rgba_box_pass(data, &mut scratch, width, r);
        rgba_box_pass(&scratch, data, height, r);
    }
}

/// Compute extra tile pixel padding required around artwork bounds for all active FX.
pub(super) fn extra_padding(fx: Option<&Fx>, track_blur: f64, scale: f32) -> f32 {
    let total_blur = (fx.map_or(0.0, |f| f.blur) + track_blur).clamp(0.0, 64.0);
    let mut pad = if total_blur > 0.0 {
        (total_blur as f32 * scale * 1.5 + 2.0).min(256.0)
    } else {
        0.0
    };
    if let Some(f) = fx {
        if let Some(g) = &f.glow {
            pad += (g.radius as f32 * scale * 1.6 + 2.0).min(256.0);
        }
        if let Some(o) = &f.outline {
            pad += (o.width as f32 * scale + 2.0).min(128.0);
        }
    }
    pad.min(320.0).ceil()
}

/// Apply all enabled per-layer / per-composite-group cinema FX in cinematic order:
/// 1. Directional alpha-locked cel shadow (`shade`) on original artwork
/// 2. Directional alpha-locked rim light (`rim`) on original artwork
/// 3. Silhouette ink outline (`outline`) painted cleanly behind the shaded/lit artwork
/// 4. Atmospheric tint (`tint`)
/// 5. Glow / halation (`glow`)
/// 6. Dynamic blur / depth-of-field (`blur`)
pub(super) fn apply(tile: &mut Pixmap, fx: Option<&Fx>, track_blur: f64, scale: f32) {
    let w = tile.width() as usize;
    let h = tile.height() as usize;
    if w == 0 || h == 0 {
        return;
    }

    if let Some(f) = fx {
        // Capture base silhouette alpha BEFORE outline dilation so cel shade & rim light
        // never paint over the dark ink outline.
        let base_alpha: Option<Vec<u8>> =
            if f.shade.is_some() || f.rim.is_some() || f.outline.is_some() {
                Some(tile.data().chunks_exact(4).map(|p| p[3]).collect())
            } else {
                None
            };

        // 1. Directional alpha-locked cel shading (core shadow on side opposite key light)
        if let (Some(shade), Some(alpha)) = (&f.shade, &base_alpha) {
            let (sin, cos) = (shade.angle as f32).to_radians().sin_cos();
            let dist = (shade.width as f32 * scale).clamp(0.5, 256.0);
            let dx = -(cos * dist);
            let dy = -(sin * dist);
            let mut mask = directional_edge_mask(alpha, w, h, dx, dy);
            let soft = (shade.softness as f32 * scale).round().clamp(0.0, 128.0) as usize;
            if soft > 0 {
                blur_alpha(&mut mask, w, h, soft);
            }
            let [sr, sg, sb] = parse_hex(&shade.color);
            let shade_lin = [linear_u8(sr), linear_u8(sg), linear_u8(sb)];
            let op = shade.opacity as f32;
            for ((px, &a), &m) in tile.data_mut().chunks_exact_mut(4).zip(alpha).zip(&mask) {
                if a == 0 || m == 0 {
                    continue;
                }
                let weight = (m as f32 / 255.0) * op;
                let a_f = a as f32;
                let inv_a = 1.0 / a_f;
                for c in 0..3 {
                    let base = linear((px[c] as f32 * inv_a).clamp(0.0, 1.0));
                    // Multiply-tinted shadow blend preserves local color hue in shadows
                    let shadowed = base * (0.25 + 0.75 * shade_lin[c]) * (1.0 - 0.35 * weight)
                        + shade_lin[c] * 0.15 * weight;
                    let mixed = base + weight * (shadowed - base);
                    let straight = srgb(mixed.clamp(0.0, 1.0)) as f32;
                    px[c] = ((straight * a_f + 127.0) / 255.0).round().min(a_f) as u8;
                }
            }
        }

        // 2. Directional alpha-locked Klaus-style rim lighting
        if let (Some(rim), Some(alpha)) = (&f.rim, &base_alpha) {
            let (sin, cos) = (rim.angle as f32).to_radians().sin_cos();
            let dist = (rim.width as f32 * scale).clamp(0.5, 256.0);
            let dx = cos * dist;
            let dy = sin * dist;
            let mut mask = directional_edge_mask(alpha, w, h, dx, dy);
            let soft = (rim.softness as f32 * scale).round().clamp(0.0, 128.0) as usize;
            if soft > 0 {
                blur_alpha(&mut mask, w, h, soft);
            }
            let [rr, rg, rb] = parse_hex(&rim.color);
            let rim_lin = [linear_u8(rr), linear_u8(rg), linear_u8(rb)];
            let intensity = rim.intensity as f32;
            for ((px, &a), &m) in tile.data_mut().chunks_exact_mut(4).zip(alpha).zip(&mask) {
                if a == 0 || m == 0 {
                    continue;
                }
                let weight = (m as f32 / 255.0) * intensity;
                let a_f = a as f32;
                let inv_a = 1.0 / a_f;
                for c in 0..3 {
                    let base = linear((px[c] as f32 * inv_a).clamp(0.0, 1.0));
                    // Screen/additive hybrid rim for luminous highlight without harsh clipping
                    let lit = (base + rim_lin[c] * weight * (1.0 - 0.35 * base)).min(1.0);
                    let straight = srgb(lit) as f32;
                    px[c] = ((straight * a_f + 127.0) / 255.0).round().min(a_f) as u8;
                }
            }
        }

        // 3. Silhouette outline (dilated alpha painted cleanly underneath the shaded/lit artwork)
        if let (Some(outline), Some(src_alpha)) = (&f.outline, &base_alpha) {
            let rad = (outline.width as f32 * scale).round().clamp(1.0, 96.0) as usize;
            let [or, og, ob] = parse_hex(&outline.color);
            let out_c = [linear_u8(or), linear_u8(og), linear_u8(ob)];
            let op = outline.opacity as f32;
            let dilated = dilate_alpha(src_alpha, w, h, rad);
            for (px, &da) in tile.data_mut().chunks_exact_mut(4).zip(&dilated) {
                if da == 0 || px[3] == 255 {
                    continue;
                }
                let oa = (da as f32 / 255.0) * op;
                let sa = px[3] as f32 / 255.0;
                let out_a = sa + oa * (1.0 - sa);
                if out_a > 0.0 {
                    let inv = 1.0 - sa;
                    let src_c = if px[3] > 0 {
                        let inv_s = 1.0 / px[3] as f32;
                        [
                            linear(px[0] as f32 * inv_s),
                            linear(px[1] as f32 * inv_s),
                            linear(px[2] as f32 * inv_s),
                        ]
                    } else {
                        [0.0; 3]
                    };
                    let a_u8 = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
                    for c in 0..3 {
                        let straight = (src_c[c] * sa + out_c[c] * oa * inv) / out_a;
                        let s = srgb(straight.clamp(0.0, 1.0)) as f32;
                        px[c] = ((s * a_u8 as f32 + 127.0) / 255.0).round().min(a_u8 as f32) as u8;
                    }
                    px[3] = a_u8;
                }
            }
        }

        // 4. Atmospheric perspective / color tint
        if let Some(tint) = &f.tint
            && tint.amount > 0.0
        {
            let [tr, tg, tb] = parse_hex(&tint.color);
            let tint_lin = [linear_u8(tr), linear_u8(tg), linear_u8(tb)];
            let amt = tint.amount as f32;
            for px in tile.data_mut().chunks_exact_mut(4) {
                let a = px[3];
                if a == 0 {
                    continue;
                }
                let a_f = a as f32;
                let inv_a = 1.0 / a_f;
                for c in 0..3 {
                    let base = linear((px[c] as f32 * inv_a).clamp(0.0, 1.0));
                    let mixed = base + amt * (tint_lin[c] - base);
                    let straight = srgb(mixed.clamp(0.0, 1.0)) as f32;
                    px[c] = ((straight * a_f + 127.0) / 255.0).round().min(a_f) as u8;
                }
            }
        }

        // 5. Glow / Halation
        if let Some(glow) = &f.glow
            && glow.intensity > 0.0
        {
            let rad = (glow.radius as f32 * scale).round().clamp(1.0, 256.0) as usize;
            let thresh = glow.threshold as f32;
            let tint = glow.color.as_deref().map(|c| {
                let [r, g, b] = parse_hex(c);
                [linear_u8(r), linear_u8(g), linear_u8(b)]
            });
            let mut halo = vec![0u8; tile.data().len()];
            for (dst, src) in halo.chunks_exact_mut(4).zip(tile.data().chunks_exact(4)) {
                let a = src[3];
                if a == 0 {
                    continue;
                }
                let a_f = a as f32;
                let inv_a = 1.0 / a_f;
                let lin = [
                    linear((src[0] as f32 * inv_a).clamp(0.0, 1.0)),
                    linear((src[1] as f32 * inv_a).clamp(0.0, 1.0)),
                    linear((src[2] as f32 * inv_a).clamp(0.0, 1.0)),
                ];
                let lum = lin[0] * 0.2126 + lin[1] * 0.7152 + lin[2] * 0.0722;
                if lum <= thresh {
                    continue;
                }
                let factor = if thresh < 0.999 {
                    ((lum - thresh) / (1.0 - thresh)).clamp(0.0, 1.0)
                } else {
                    1.0
                };
                let ga = (a_f * factor).round().clamp(0.0, 255.0) as u8;
                dst[3] = ga;
                for c in 0..3 {
                    let col = tint.map_or(lin[c], |t| t[c]);
                    let s = srgb(col.clamp(0.0, 1.0)) as f32;
                    dst[c] = ((s * ga as f32 + 127.0) / 255.0).round().min(ga as f32) as u8;
                }
            }
            blur_rgba(&mut halo, w, h, rad);
            let intensity = glow.intensity as f32;
            for (dst, hpx) in tile
                .data_mut()
                .chunks_exact_mut(4)
                .zip(halo.chunks_exact(4))
            {
                let ha = hpx[3];
                if ha == 0 {
                    continue;
                }
                let ha_f = (ha as f32 / 255.0) * intensity;
                let da_f = dst[3] as f32 / 255.0;
                let out_a = (da_f + ha_f * (1.0 - da_f)).clamp(0.0, 1.0);
                if out_a <= 0.0 {
                    continue;
                }
                let inv_ha = 1.0 / ha as f32;
                let h_lin = [
                    linear((hpx[0] as f32 * inv_ha).clamp(0.0, 1.0)) * ha_f,
                    linear((hpx[1] as f32 * inv_ha).clamp(0.0, 1.0)) * ha_f,
                    linear((hpx[2] as f32 * inv_ha).clamp(0.0, 1.0)) * ha_f,
                ];
                let d_lin = if dst[3] > 0 {
                    let inv_da = 1.0 / dst[3] as f32;
                    [
                        linear((dst[0] as f32 * inv_da).clamp(0.0, 1.0)) * da_f,
                        linear((dst[1] as f32 * inv_da).clamp(0.0, 1.0)) * da_f,
                        linear((dst[2] as f32 * inv_da).clamp(0.0, 1.0)) * da_f,
                    ]
                } else {
                    [0.0; 3]
                };
                let out_a_u8 = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
                for c in 0..3 {
                    let premul = (d_lin[c] + h_lin[c]).min(out_a);
                    let straight = srgb((premul / out_a).clamp(0.0, 1.0)) as f32;
                    dst[c] = ((straight * out_a_u8 as f32 + 127.0) / 255.0)
                        .round()
                        .min(out_a_u8 as f32) as u8;
                }
                dst[3] = out_a_u8;
            }
        }
    }

    // 6. Dynamic blur (static fx.blur + animated blur track)
    let total_blur = (fx.map_or(0.0, |f| f.blur) + track_blur).clamp(0.0, 64.0);
    let blur_rad = (total_blur as f32 * scale).round().min(256.0) as usize;
    if blur_rad > 0 {
        blur_rgba(tile.data_mut(), w, h, blur_rad);
    }
}

/// Sample `alpha(x, y) - alpha(x + dx, y + dy)` with bilinear interpolation so
/// directional rim/shade masks stay smooth at arbitrary angles and subpixel widths.
fn directional_edge_mask(alpha: &[u8], w: usize, h: usize, dx: f32, dy: f32) -> Vec<u8> {
    let mut out = vec![0u8; alpha.len()];
    let wf = w as f32;
    let hf = h as f32;
    for y in 0..h {
        let sy = y as f32 + dy;
        for x in 0..w {
            let a = alpha[y * w + x];
            if a == 0 {
                continue;
            }
            let sx = x as f32 + dx;
            let shifted = sample_alpha_bilinear(alpha, w, h, wf, hf, sx, sy);
            let diff = (a as f32 - shifted).clamp(0.0, 255.0);
            out[y * w + x] = diff.round() as u8;
        }
    }
    out
}

fn sample_alpha_bilinear(
    alpha: &[u8],
    w: usize,
    h: usize,
    wf: f32,
    hf: f32,
    x: f32,
    y: f32,
) -> f32 {
    if x < -1.0 || y < -1.0 || x >= wf || y >= hf {
        return 0.0;
    }
    let x0 = x.floor() as isize;
    let y0 = y.floor() as isize;
    let fx = x - x0 as f32;
    let fy = y - y0 as f32;
    let get = |ix: isize, iy: isize| -> f32 {
        if ix < 0 || iy < 0 || ix >= w as isize || iy >= h as isize {
            0.0
        } else {
            alpha[iy as usize * w + ix as usize] as f32
        }
    };
    let a = get(x0, y0) * (1.0 - fx) + get(x0 + 1, y0) * fx;
    let b = get(x0, y0 + 1) * (1.0 - fx) + get(x0 + 1, y0 + 1) * fx;
    a * (1.0 - fy) + b * fy
}

/// Fast circular-approximated morphological dilation of an alpha mask for silhouette ink outlines.
fn dilate_alpha(src: &[u8], w: usize, h: usize, radius: usize) -> Vec<u8> {
    if radius == 0 {
        return src.to_vec();
    }
    let r = radius as isize;
    let r2 = r * r;
    let mut offsets = Vec::new();
    for dy in -r..=r {
        for dx in -r..=r {
            if dx * dx + dy * dy <= r2 {
                offsets.push((dx, dy));
            }
        }
    }
    // For larger radii (> 6 px), use separable 2-pass max filter for speed.
    if radius > 6 {
        let mut horiz = vec![0u8; src.len()];
        for y in 0..h {
            let row = &src[y * w..(y + 1) * w];
            let out_row = &mut horiz[y * w..(y + 1) * w];
            for (x, dst) in out_row.iter_mut().enumerate() {
                let lo = x.saturating_sub(radius);
                let hi = (x + radius + 1).min(w);
                let mut m = 0u8;
                for &v in &row[lo..hi] {
                    if v > m {
                        m = v;
                        if m == 255 {
                            break;
                        }
                    }
                }
                *dst = m;
            }
        }
        let mut out = vec![0u8; src.len()];
        for y in 0..h {
            let lo = y.saturating_sub(radius);
            let hi = (y + radius + 1).min(h);
            for x in 0..w {
                let mut m = 0u8;
                for yy in lo..hi {
                    let v = horiz[yy * w + x];
                    if v > m {
                        m = v;
                        if m == 255 {
                            break;
                        }
                    }
                }
                out[y * w + x] = m;
            }
        }
        return out;
    }

    let mut out = vec![0u8; src.len()];
    for y in 0..h {
        let yi = y as isize;
        for x in 0..w {
            let xi = x as isize;
            let mut best = 0u8;
            for &(dx, dy) in &offsets {
                let nx = xi + dx;
                let ny = yi + dy;
                if nx >= 0 && ny >= 0 && nx < w as isize && ny < h as isize {
                    let v = src[ny as usize * w + nx as usize];
                    if v > best {
                        best = v;
                        if best == 255 {
                            break;
                        }
                    }
                }
            }
            out[y * w + x] = best;
        }
    }
    out
}

/// Scene-wide half-resolution cinematic bloom pass in linear light with 2x2 box downsample
/// and bilinear upsampling (flicker-free, halo-smooth).
pub(super) fn scene_bloom(
    out: &mut Pixmap,
    margin: [u32; 2],
    strength: f32,
    threshold: f32,
    radius: f32,
) {
    if strength <= 0.0 {
        return;
    }
    let [x0, y0] = margin;
    let (w, h) = (out.width(), out.height());
    let cw = w.saturating_sub(2 * x0) as usize;
    let ch = h.saturating_sub(2 * y0) as usize;
    if cw < 4 || ch < 4 {
        return;
    }
    let bw = (cw / 2).max(1);
    let bh = (ch / 2).max(1);
    let mut buf = vec![0u8; bw * bh * 4];
    let src_data = out.data();
    let stride = w as usize;
    let inv_thresh = 1.0 / (1.0 - threshold).max(0.01);
    // 2x2 box filter downsample in linear light eliminates 1px highlight shimmer/flicker
    for by in 0..bh {
        let sy0 = y0 as usize + (by * 2).min(ch - 1);
        let sy1 = y0 as usize + (by * 2 + 1).min(ch - 1);
        for bx in 0..bw {
            let sx0 = x0 as usize + (bx * 2).min(cw - 1);
            let sx1 = x0 as usize + (bx * 2 + 1).min(cw - 1);
            let mut r = 0.0f32;
            let mut g = 0.0f32;
            let mut b = 0.0f32;
            for (sy, sx) in [(sy0, sx0), (sy0, sx1), (sy1, sx0), (sy1, sx1)] {
                let idx = 4 * (sy * stride + sx);
                r += linear_u8(src_data[idx]);
                g += linear_u8(src_data[idx + 1]);
                b += linear_u8(src_data[idx + 2]);
            }
            r *= 0.25;
            g *= 0.25;
            b *= 0.25;
            let lum = r * 0.2126 + g * 0.7152 + b * 0.0722;
            if lum > threshold {
                let knee = ((lum - threshold) * inv_thresh).clamp(0.0, 1.0);
                let bi = 4 * (by * bw + bx);
                buf[bi] = srgb((r * knee).clamp(0.0, 1.0));
                buf[bi + 1] = srgb((g * knee).clamp(0.0, 1.0));
                buf[bi + 2] = srgb((b * knee).clamp(0.0, 1.0));
                buf[bi + 3] = 255;
            }
        }
    }
    let rad = (radius * 0.5).round().clamp(1.0, 64.0) as usize;
    blur_rgba(&mut buf, bw, bh, rad);
    let dst_data = out.data_mut();
    // Bilinear upsample eliminates 2x2 blocky bloom halos
    for y in 0..ch {
        let fy_full = (y as f32 + 0.5) * 0.5 - 0.5;
        let by0 = fy_full.floor().clamp(0.0, (bh - 1) as f32) as usize;
        let by1 = (by0 + 1).min(bh - 1);
        let wy = (fy_full - by0 as f32).clamp(0.0, 1.0);
        let sy = y0 as usize + y;
        let row0 = by0 * bw;
        let row1 = by1 * bw;
        for x in 0..cw {
            let fx_full = (x as f32 + 0.5) * 0.5 - 0.5;
            let bx0 = fx_full.floor().clamp(0.0, (bw - 1) as f32) as usize;
            let bx1 = (bx0 + 1).min(bw - 1);
            let wx = (fx_full - bx0 as f32).clamp(0.0, 1.0);
            let i00 = 4 * (row0 + bx0);
            let i10 = 4 * (row0 + bx1);
            let i01 = 4 * (row1 + bx0);
            let i11 = 4 * (row1 + bx1);
            if (buf[i00]
                | buf[i00 + 1]
                | buf[i00 + 2]
                | buf[i10]
                | buf[i10 + 1]
                | buf[i10 + 2]
                | buf[i01]
                | buf[i01 + 1]
                | buf[i01 + 2]
                | buf[i11]
                | buf[i11 + 1]
                | buf[i11 + 2])
                == 0
            {
                continue;
            }
            let w00 = (1.0 - wx) * (1.0 - wy);
            let w10 = wx * (1.0 - wy);
            let w01 = (1.0 - wx) * wy;
            let w11 = wx * wy;
            let idx = 4 * (sy * stride + x0 as usize + x);
            let d = &mut dst_data[idx..idx + 3];
            for c in 0..3 {
                let b_lin = linear_u8(buf[i00 + c]) * w00
                    + linear_u8(buf[i10 + c]) * w10
                    + linear_u8(buf[i01 + c]) * w01
                    + linear_u8(buf[i11 + c]) * w11;
                let cur = linear_u8(d[c]);
                let combined = cur + b_lin * strength * (1.0 - 0.25 * cur);
                d[c] = srgb(combined.min(1.0));
            }
        }
    }
}
