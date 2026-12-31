//! Authoring helpers. Every output is an ordinary safe SVG or PNG.
use super::*;
use tiny_skia::{Pixmap, Transform};

pub struct Group {
    pub id: String,
    pub svg: String,
    pub bounds: [f64; 4],
}

pub fn split_svg(source: &str) -> Result<([f64; 2], Vec<Group>)> {
    let size = svg(source.as_bytes())?.size();
    let doc = roxmltree::Document::parse(source)?;
    let root = doc.root_element();
    let view = root
        .attribute("viewBox")
        .context("rig SVG needs viewBox")?
        .split_ascii_whitespace()
        .map(str::parse::<f32>)
        .collect::<Result<Vec<_>, _>>()?;
    ensure!(
        view == [0., 0., size.width(), size.height()] && root.attribute("opacity").is_none(),
        "use viewBox='0 0 W H' at natural size and put opacity on groups"
    );
    let mut nodes = root.children().filter(|n| n.is_element()).peekable();
    let prefix = &source[..nodes.peek().context("missing groups")?.range().start];
    let suffix = &source[source[..root.range().end]
        .rfind("</")
        .context("missing closing svg")?..root.range().end];
    let mut groups = vec![];
    let mut seen = std::collections::BTreeSet::new();
    let mut bytes = 0;
    for n in nodes {
        ensure!(
            groups.len() < 32 && n.has_tag_name("g"),
            "use up to 32 named top-level g elements"
        );
        let id = n.attribute("id").context("rig group needs id")?.to_owned();
        ensure!(seen.insert(id.clone()), "duplicate rig group {id}");
        let part = &source[n.range()];
        bytes += prefix.len() + part.len() + suffix.len();
        ensure!(bytes <= 4 * 1024 * 1024, "split SVG budget exceeded");
        let isolated = format!("{prefix}{part}{suffix}");
        let tree = svg(isolated.as_bytes())?;
        let b = tree.root().abs_stroke_bounding_box();
        groups.push(Group {
            id,
            svg: isolated,
            bounds: [b.x(), b.y(), b.width(), b.height()].map(f64::from),
        });
    }
    Ok(([size.width().into(), size.height().into()], groups))
}

/// Inverse-map two triangles per cell. Horizontal displacement is pinned
/// at the top and side edges. The tent profile keeps every row monotone.
pub fn bend_frames(data: &[u8], bend: f64, budget: &mut u32) -> Result<([u32; 2], Vec<Vec<u8>>)> {
    ensure!(bend > 0. && bend <= 0.3, "bend must be in (0, 0.3]");
    ensure!(!footage::is_video(data), "expected a still image");
    let [w, h] = image_size(data)?;
    let cost = w * h * 8;
    ensure!(
        cost <= 8 * 1024 * 1024 && cost <= *budget,
        "mesh pixel budget exceeded"
    );
    *budget -= cost;
    let src = if is_png(data) {
        Pixmap::decode_png(data)?
    } else {
        let mut p = Pixmap::new(w, h).context("invalid image")?;
        draw_svg(data, [w as f32, h as f32], Transform::identity(), &mut p)?;
        p
    };
    let mut frames = vec![];
    let mut dst = src.clone();
    for phase in 0..8 {
        let mut grid = [[0.; 5]; 9];
        for (row, vertices) in grid.iter_mut().enumerate() {
            let v = row as f64 / 8.;
            let shift = bend * v * ((phase as f64 / 8. - v * 0.55) * std::f64::consts::TAU).sin();
            for (col, d) in vertices.iter_mut().enumerate() {
                let u = col as f64 / 4.;
                *d = w as f64 * (u + shift * (1. - (2. * u - 1.).abs()));
            }
        }
        for y in 0..h {
            let v = (y as f64 + 0.5) * 8. / h as f64;
            let row = (v as usize).min(7);
            let t = (v - row as f64).clamp(0.0, 1.0);
            let lerp = |a: f64, b: f64| a + (b - a) * t;
            let mut x = 0;
            for col in 0..4 {
                let a = grid[row][col];
                let b = grid[row][col + 1];
                let c = grid[row + 1][col];
                let d = grid[row + 1][col + 1];
                let diagonal = lerp(a, d);
                while x < w && (x as f64 + 0.5) < lerp(b, d) {
                    let dx = x as f64 + 0.5 - diagonal;
                    let denom = if dx < 0. { d - c } else { b - a };
                    let u = if denom.abs() > 1e-9 {
                        t + dx / denom
                    } else {
                        t
                    };
                    let sx = (((col as f64 + u).clamp(0.0, 4.0) * w as f64 / 4.) as u32).min(w - 1);
                    dst.pixels_mut()[(y * w + x) as usize] = src.pixels()[(y * w + sx) as usize];
                    x += 1;
                }
            }
        }
        frames.push(dst.encode_png()?);
    }
    Ok(([w, h], frames))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mesh_budget_and_transparency() {
        let data=br#"<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 40 40'><rect x='17' width='6' height='40'/></svg>"#;
        assert!(bend_frames(data, 0.2, &mut 100).is_err());
        let mut budget = 40 * 40 * 8;
        let (_, frames) = bend_frames(data, 0.2, &mut budget).unwrap();
        assert_eq!(budget, 0);
        assert_ne!(frames[0], frames[4]);
        for frame in frames {
            let pix = Pixmap::decode_png(&frame).unwrap();
            assert_eq!(pix.pixel(20, 0).unwrap().alpha(), 255);
            assert_eq!(pix.pixel(0, 39).unwrap().alpha(), 0);
        }
    }
}
