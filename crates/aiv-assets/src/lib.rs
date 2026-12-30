use aiv_ir::*;
use anyhow::{Context, Result, ensure};
use std::collections::BTreeMap;
pub type Assets = BTreeMap<String, Vec<u8>>;
fn font(alias: &str) -> Result<&'static [u8]> {
    Ok(match alias {
        "@Latin" => include_bytes!("../fonts/NotoSans-Regular.ttf"),
        "@Bengali" => include_bytes!("../fonts/NotoSansBengali-Regular.ttf"),
        "@Devanagari" => include_bytes!("../fonts/NotoSansDevanagari-Regular.ttf"),
        "@MeeteiMayek" => include_bytes!("../fonts/NotoSansMeeteiMayek-Regular.ttf"),
        _ => anyhow::bail!("unsupported font"),
    })
}
pub fn image_size(data: &[u8]) -> Result<[u32; 2]> {
    ensure!(
        data.len() >= 24 && data.starts_with(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR"),
        "expected PNG"
    );
    let size = [16, 20].map(|i| u32::from_be_bytes(data[i..i + 4].try_into().unwrap()));
    ensure!(
        size.iter().all(|x| (1..=8192).contains(x)) && size[0] * size[1] <= 16777216,
        "image budget exceeded"
    );
    Ok(size)
}
pub fn resolve(movie: &Movie, mut load: impl FnMut(&str) -> Result<Vec<u8>>) -> Result<Assets> {
    let mut assets = Assets::new();
    let mut total = 0;
    let mut pixels = 0;
    for node in movie.scenes.iter().flat_map(|s| &s.nodes) {
        let name = match &node.shape {
            Shape::Image { asset, .. } => asset,
            Shape::Text { font, .. } => font,
            _ => continue,
        };
        if !assets.contains_key(name) {
            let bytes = if name.starts_with('@') {
                font(name)?.to_vec()
            } else {
                let bytes = load(name).with_context(|| format!("missing asset {name}"))?;
                let [w, h] = image_size(&bytes)?;
                pixels += w * h;
                ensure!(pixels <= 32 * 1024 * 1024, "pixel budget exceeded");
                tiny_skia::Pixmap::decode_png(&bytes).context("invalid PNG")?;
                bytes
            };
            total += bytes.len();
            ensure!(total <= 128 * 1024 * 1024, "asset budget exceeded");
            assets.insert(name.clone(), bytes);
        }
        if let Shape::Text { value, .. } = &node.shape {
            let face = rustybuzz::Face::from_slice(&assets[name], 0).context("font")?;
            let mut buf = rustybuzz::UnicodeBuffer::new();
            buf.push_str(value);
            buf.guess_segment_properties();
            ensure!(
                rustybuzz::shape(&face, &[], buf)
                    .glyph_infos()
                    .iter()
                    .all(|g| g.glyph_id != 0),
                "missing glyph on line {}",
                node.line
            );
        }
    }
    Ok(assets)
}
