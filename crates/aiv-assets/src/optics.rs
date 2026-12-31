//! Authoring-time defocus on premultiplied RGBA with transparent overscan.
use super::*;
use tiny_skia::{Pixmap, Transform};

// Transpose on output so one sliding window handles both axes.
fn pass(src: &[u8], dst: &mut [u8], width: usize, r: usize) {
    let height = src.len() / (4 * width);
    let divisor = (2 * r + 1) as u32;
    for (y, row) in src.chunks_exact(4 * width).enumerate() {
        for c in 0..4 {
            let mut sum: u32 = row.chunks_exact(4).take(r).map(|p| u32::from(p[c])).sum();
            for x in 0..width {
                if x + r < width {
                    sum += u32::from(row[4 * (x + r) + c]);
                }
                if x > r {
                    sum -= u32::from(row[4 * (x - r - 1) + c]);
                }
                dst[4 * (x * height + y) + c] = ((sum + divisor / 2) / divisor) as u8;
            }
        }
    }
}

/// Return PNG bytes and padded dimensions in source pixels.
pub fn soften(
    data: &[u8],
    radius: u32,
    shade: bool,
    budget: &mut u32,
) -> Result<(Vec<u8>, [u32; 2])> {
    ensure!((1..=48).contains(&radius), "invalid lens radius");
    expose(
        data,
        Exposure {
            radius,
            shade,
            ..Default::default()
        },
        budget,
    )
}

#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Exposure {
    pub radius: u32,
    pub shade: bool,
    pub trail: [i32; 2],
    pub mirror: u8,
}
impl Exposure {
    pub fn padding(self) -> u32 {
        self.radius
            + self.trail[0]
                .unsigned_abs()
                .max(self.trail[1].unsigned_abs())
    }
}
pub fn expose(data: &[u8], effect: Exposure, budget: &mut u32) -> Result<(Vec<u8>, [u32; 2])> {
    let Exposure {
        radius,
        shade,
        trail,
        mirror,
    } = effect;
    ensure!(
        radius <= 48 && trail.iter().all(|n| n.unsigned_abs() <= 20),
        "invalid exposure"
    );
    ensure!(!footage::is_video(data), "expected a still image");
    let pad = effect.padding();
    let [w, h] = image_size(data)?;
    let (pw, ph) = (w + 2 * pad, h * if mirror > 0 { 2 } else { 1 } + 2 * pad);
    ensure!(
        pw <= 8192 && ph <= 8192 && pw * ph <= 4_194_304 && pw * ph <= *budget,
        "lens pixel budget exceeded"
    );
    *budget -= pw * ph;
    let mut padded = Pixmap::new(pw, ph).context("invalid lens dimensions")?;
    let mut source = if is_png(data) {
        Pixmap::decode_png(data)?
    } else {
        let mut pix = Pixmap::new(w, h).context("invalid lens image")?;
        draw_svg(data, [w as f32, h as f32], Transform::identity(), &mut pix)?;
        pix
    };
    if shade {
        for px in source.data_mut().chunks_exact_mut(4) {
            px[..3].fill(0);
        }
    }
    padded.draw_pixmap(
        pad as i32,
        pad as i32,
        source.as_ref(),
        &Default::default(),
        Transform::identity(),
        None,
    );
    if mirror > 0 {
        for y in 0..h {
            let alpha = mirror as f64 / 255. * (1. - y as f64 / h as f64).powi(2);
            let row = ((pad + h + y) * pw + pad) as usize;
            let reflected = ((h - y - 1) * w) as usize;
            for x in 0..w as usize {
                for c in 0..4 {
                    padded.data_mut()[4 * (row + x) + c] =
                        (source.data()[4 * (reflected + x) + c] as f64 * alpha).round() as u8;
                }
            }
        }
    }
    let mut scratch = vec![0; padded.data().len()];
    for r in [radius.div_ceil(2), radius / 2] {
        if r != 0 {
            pass(padded.data(), &mut scratch, pw as usize, r as usize);
            pass(&scratch, padded.data_mut(), ph as usize, r as usize);
        }
    }
    // Integrate nine shutter samples in premultiplied color space.
    if trail != [0, 0] {
        scratch.copy_from_slice(padded.data());
        for y in 0..ph as i32 {
            for x in 0..pw as i32 {
                let mut sum = [0u16; 4];
                for i in -4..=4 {
                    let sx = x + trail[0] * i / 4;
                    let sy = y + trail[1] * i / 4;
                    if (0..pw as i32).contains(&sx) && (0..ph as i32).contains(&sy) {
                        let j = 4 * (sy as usize * pw as usize + sx as usize);
                        for c in 0..4 {
                            sum[c] += scratch[j + c] as u16;
                        }
                    }
                }
                let j = 4 * (y as usize * pw as usize + x as usize);
                padded.data_mut()[j..j + 4].copy_from_slice(&sum.map(|v| ((v + 4) / 9) as u8));
            }
        }
    }
    Ok((padded.encode_png()?, [pw, ph]))
}

/// Low resolution transparent light shafts or layered valley mist.
pub fn atmosphere(rays: bool) -> Result<Vec<u8>> {
    let mut img = Pixmap::new(480, 270).context("atmosphere")?;
    for (i, px) in img.data_mut().chunks_exact_mut(4).enumerate() {
        let x = (i % 480) as f64 / 480.;
        let y = (i / 480) as f64 / 270.;
        let (tint, strength) = if rays {
            let a = (x - 0.26).atan2(y + 0.2);
            let bands =
                (0.52 + 0.26 * (33. * a).sin() + 0.17 * (65. * a).cos() + 0.05 * (116. * a).sin())
                    .powi(2);
            (
                [255., 231., 178.],
                bands * (1. - y) * (1. - a.abs()).max(0.),
            )
        } else {
            let u = x * 9. + (y * 14.).sin();
            let v = y * 23. + (x * 12.).cos();
            let noise = (u + v).sin()
                + 0.52 * (2.4 * u - v).cos()
                + 0.24 * (4.8 * u + 2.1 * v).sin()
                + 0.13 * (u * 11. - v * 3.).cos();
            let distance = (y - 0.68 + 0.055 * noise) * 4.5;
            (
                [204., 226., 245.],
                (-distance * distance).exp() * (0.63 + 0.16 * noise),
            )
        };
        let alpha = (strength * 255.).round() as u8;
        px[3] = alpha;
        px[..3].copy_from_slice(&tint.map(|c| (c * alpha as f64 / 255.) as u8));
    }
    Ok(img.encode_png()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn transparent_padding_and_shadow_preserve_alpha() {
        let mut src = Pixmap::new(9, 5).unwrap();
        src.fill(tiny_skia::Color::from_rgba8(255, 0, 0, 255));
        let png = src.encode_png().unwrap();
        assert!(soften(&png, 2, false, &mut 116).is_err());
        let mut budget = 234;
        let (color, dim) = soften(&png, 2, false, &mut budget).unwrap();
        let (shadow, _) = soften(&png, 2, true, &mut budget).unwrap();
        assert_eq!(dim, [13, 9]);
        assert_eq!(budget, 0);
        let a = Pixmap::decode_png(&color).unwrap();
        let b = Pixmap::decode_png(&shadow).unwrap();
        assert_eq!(a.pixel(6, 4).unwrap().alpha(), 255);
        assert!((1..255).contains(&a.pixel(1, 4).unwrap().alpha()));
        for (p, q) in a.pixels().iter().zip(b.pixels()) {
            assert_eq!(p.alpha(), q.alpha());
            assert_eq!(p.red(), p.alpha());
            assert_eq!(q.red(), 0);
        }
    }

    #[test]
    fn shutter_spreads_ink_along_motion_and_mirror_fades() {
        let data=br#"<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 9 9'><rect x='4' y='6' width='1' height='3'/></svg>"#;
        let (bytes, dims) = expose(
            data,
            Exposure {
                trail: [4, 0],
                mirror: 255,
                ..Default::default()
            },
            &mut 1000,
        )
        .unwrap();
        assert_eq!(dims, [17, 26]);
        let p = Pixmap::decode_png(&bytes).unwrap();
        assert_eq!(p.pixel(8, 9).unwrap().alpha(), 0);
        assert!(p.pixel(5, 11).unwrap().alpha() > 0);
        assert_eq!(p.pixel(8, 12).unwrap(), p.pixel(8, 13).unwrap());
        assert!(p.pixel(8, 13).unwrap().alpha() > p.pixel(8, 15).unwrap().alpha());
        assert!(
            expose(
                data,
                Exposure {
                    trail: [21, 0],
                    ..Default::default()
                },
                &mut 1000
            )
            .is_err()
        );
    }
}
