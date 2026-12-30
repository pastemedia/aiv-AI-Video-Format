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
    let [w, h] = image_size(data)?;
    let (pw, ph) = (w + 2 * radius, h + 2 * radius);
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
        radius as i32,
        radius as i32,
        source.as_ref(),
        &Default::default(),
        Transform::identity(),
        None,
    );
    let mut scratch = vec![0; padded.data().len()];
    for r in [radius.div_ceil(2), radius / 2] {
        if r != 0 {
            pass(padded.data(), &mut scratch, pw as usize, r as usize);
            pass(&scratch, padded.data_mut(), ph as usize, r as usize);
        }
    }
    Ok((padded.encode_png()?, [pw, ph]))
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
}
