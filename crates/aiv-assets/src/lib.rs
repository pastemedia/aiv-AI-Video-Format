use aiv_ir::*;
use anyhow::{Context, Result, ensure};
use std::collections::BTreeMap;
pub type Assets = BTreeMap<String, Vec<u8>>;
pub type SvgTree = resvg::usvg::Tree;
fn font(alias: &str) -> Result<&'static [u8]> {
    Ok(match alias {
        "@Latin" => include_bytes!("../fonts/NotoSans-Regular.ttf"),
        "@Bengali" => include_bytes!("../fonts/NotoSansBengali-Regular.ttf"),
        "@Devanagari" => include_bytes!("../fonts/NotoSansDevanagari-Regular.ttf"),
        "@MeeteiMayek" => include_bytes!("../fonts/NotoSansMeeteiMayek-Regular.ttf"),
        _ => anyhow::bail!("unsupported font"),
    })
}
pub mod cel;
pub mod footage;
pub mod mesh;
pub mod optics;
pub mod puppet;
pub fn image_size(data: &[u8]) -> Result<[u32; 2]> {
    if footage::is_video(data) {
        return Ok(footage::inspect(data)?.0);
    }
    if cel::is_cel(data) {
        return Ok(cel::inspect(data)?.size);
    }
    if !is_png(data) {
        let s = svg(data)?.size().to_int_size();
        return Ok([s.width(), s.height()]);
    }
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
pub fn validate_image(data: &[u8]) -> Result<[u32; 2]> {
    let size = image_size(data)?;
    if is_png(data) {
        tiny_skia::Pixmap::decode_png(data).context("invalid PNG")?;
    }
    Ok(size)
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum AssetKind {
    Image,
    Mesh,
    Font,
}

/// True when `data` begins with a TrueType or OpenType font header.
pub fn is_font(data: &[u8]) -> bool {
    matches!(
        data.get(..4),
        Some([0x00, 0x01, 0x00, 0x00] | b"OTTO" | b"true" | b"ttcf")
    )
}

pub fn resolve(movie: &Movie, mut load: impl FnMut(&str) -> Result<Vec<u8>>) -> Result<Assets> {
    let mut assets = Assets::new();
    let mut total = 0;
    let mut pixels = 0u64;
    for node in movie.scenes.iter().flat_map(|s| &s.nodes) {
        let (name, kind) = match &node.shape {
            Shape::Image { asset, .. } => (asset, AssetKind::Image),
            Shape::Mesh { asset, .. } => (asset, AssetKind::Mesh),
            Shape::Text { font, .. } => (font, AssetKind::Font),
            _ => continue,
        };
        if !assets.contains_key(name) {
            let bytes = match kind {
                AssetKind::Font => {
                    if name.starts_with('@') {
                        font(name)?.to_vec()
                    } else {
                        let bytes = load(name)
                            .with_context(|| format!("missing custom font asset {name}"))?;
                        ensure!(
                            bytes.len() <= 16 * 1024 * 1024 && is_font(&bytes),
                            "invalid TTF/OTF font asset {name}"
                        );
                        rustybuzz::Face::from_slice(&bytes, 0)
                            .with_context(|| format!("corrupt font asset {name}"))?;
                        bytes
                    }
                }
                AssetKind::Mesh => {
                    let bytes = load(name).with_context(|| format!("missing mesh asset {name}"))?;
                    mesh::inspect(&bytes).with_context(|| format!("invalid mesh asset {name}"))?;
                    bytes
                }
                AssetKind::Image => {
                    let bytes = load(name).with_context(|| format!("missing asset {name}"))?;
                    let [w, h] = image_size(&bytes)?;
                    pixels = pixels.saturating_add(u64::from(w) * u64::from(h));
                    ensure!(pixels <= 256 * 1024 * 1024, "pixel budget exceeded");
                    if is_png(&bytes) {
                        tiny_skia::Pixmap::decode_png(&bytes).context("invalid PNG")?;
                    }
                    bytes
                }
            };
            total += bytes.len();
            ensure!(total <= 384 * 1024 * 1024, "asset budget exceeded");
            assets.insert(name.clone(), bytes);
        }
        if let Shape::Text { value, .. } = &node.shape {
            let face = rustybuzz::Face::from_slice(&assets[name], 0).context("font")?;
            for value in value.split('\n') {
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
    }
    Ok(assets)
}

pub fn is_png(data: &[u8]) -> bool {
    data.starts_with(b"\x89PNG\r\n\x1a\n")
}

fn is_local_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.starts_with(|c: char| c.is_ascii_alphabetic())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// Returns true if the SVG uses rich local paint/clip definitions beyond `svg-basic`.
pub fn svg_uses_rich_defs(data: &[u8]) -> bool {
    let Ok(source) = std::str::from_utf8(data) else {
        return false;
    };
    let Ok(doc) = roxmltree::Document::parse_with_options(
        source,
        roxmltree::ParsingOptions {
            nodes_limit: 8192,
            ..Default::default()
        },
    ) else {
        return false;
    };
    for node in doc.descendants() {
        if !node.is_element() {
            continue;
        }
        if matches!(
            node.tag_name().name(),
            "defs" | "linearGradient" | "radialGradient" | "stop" | "clipPath"
        ) {
            return true;
        }
        for a in node.attributes() {
            if matches!(
                a.name(),
                "clip-path"
                    | "clip-rule"
                    | "stroke-dasharray"
                    | "stroke-dashoffset"
                    | "stroke-miterlimit"
            ) {
                return true;
            }
        }
    }
    false
}

/// Only self-contained geometry and local paint/clip definitions are allowed.
/// Inspect decoded XML attributes before handing the document to the vector parser,
/// with all external image/font loaders disabled.
pub fn svg(data: &[u8]) -> Result<resvg::usvg::Tree> {
    use resvg::usvg::{ImageHrefResolver, Options, Tree};
    use std::collections::BTreeSet;
    ensure!(data.len() <= 2 * 1024 * 1024, "SVG budget exceeded");
    let source = std::str::from_utf8(data)?;
    let doc = roxmltree::Document::parse_with_options(
        source,
        roxmltree::ParsingOptions {
            nodes_limit: 8192,
            ..Default::default()
        },
    )?;
    let root = doc.root_element();
    ensure!(
        root.has_tag_name(("http://www.w3.org/2000/svg", "svg")),
        "expected SVG root"
    );
    let mut local_paints = BTreeSet::new();
    let mut local_clips = BTreeSet::new();
    for node in doc.descendants() {
        if !node.is_element() {
            continue;
        }
        match node.tag_name().name() {
            "linearGradient" | "radialGradient" => {
                if let Some(id) = node.attribute("id") {
                    ensure!(is_local_id(id), "invalid SVG gradient id");
                    local_paints.insert(id);
                }
            }
            "clipPath" => {
                if let Some(id) = node.attribute("id") {
                    ensure!(is_local_id(id), "invalid SVG clipPath id");
                    local_clips.insert(id);
                }
            }
            _ => {}
        }
    }
    let mut opacity_groups = 0usize;
    for node in doc.descendants() {
        ensure!(
            !node.is_pi() && (!node.is_text() || node.text().unwrap_or("").trim().is_empty()),
            "unsupported SVG content"
        );
        if !node.is_element() {
            continue;
        }
        ensure!(
            node.ancestors().count() <= 32,
            "SVG nesting budget exceeded"
        );
        if node.has_tag_name("g") && node.attribute("opacity").is_some() {
            opacity_groups += 1;
            ensure!(
                opacity_groups <= 32
                    && node
                        .ancestors()
                        .filter(|a| a.has_tag_name("g") && a.attribute("opacity").is_some())
                        .count()
                        <= 2,
                "SVG isolated group budget exceeded"
            );
        }
        ensure!(
            node.tag_name().namespace() == root.tag_name().namespace()
                && (node == root
                    || matches!(
                        node.tag_name().name(),
                        "g" | "circle"
                            | "rect"
                            | "path"
                            | "ellipse"
                            | "polygon"
                            | "line"
                            | "polyline"
                            | "defs"
                            | "linearGradient"
                            | "radialGradient"
                            | "stop"
                            | "clipPath"
                    )),
            "unsupported SVG element"
        );
        if node.has_tag_name("stop") {
            ensure!(
                node.parent().is_some_and(|p| matches!(
                    p.tag_name().name(),
                    "linearGradient" | "radialGradient"
                )),
                "SVG stop must be inside a gradient"
            );
        }
        for a in node.attributes() {
            ensure!(
                a.namespace().is_none()
                    && matches!(
                        a.name(),
                        "width"
                            | "height"
                            | "viewBox"
                            | "preserveAspectRatio"
                            | "cx"
                            | "cy"
                            | "r"
                            | "rx"
                            | "ry"
                            | "fx"
                            | "fy"
                            | "x"
                            | "y"
                            | "x1"
                            | "y1"
                            | "x2"
                            | "y2"
                            | "fill"
                            | "fill-rule"
                            | "fill-opacity"
                            | "stroke"
                            | "stroke-width"
                            | "stroke-linejoin"
                            | "stroke-linecap"
                            | "stroke-opacity"
                            | "stroke-dasharray"
                            | "stroke-dashoffset"
                            | "stroke-miterlimit"
                            | "opacity"
                            | "d"
                            | "transform"
                            | "points"
                            | "id"
                            | "offset"
                            | "stop-color"
                            | "stop-opacity"
                            | "gradientUnits"
                            | "gradientTransform"
                            | "spreadMethod"
                            | "clip-path"
                            | "clip-rule"
                            | "clipPathUnits"
                    ),
                "unsupported SVG attribute {}",
                a.name()
            );
            if a.name() != "id" {
                let low = a.value().to_ascii_lowercase();
                ensure!(
                    !low.contains("http:")
                        && !low.contains("https:")
                        && !low.contains("file:")
                        && !low.contains("data:"),
                    "external URI disallowed in SVG attribute {}",
                    a.name()
                );
                if low.contains("url(") {
                    let trimmed = a.value().trim();
                    let target = trimmed
                        .strip_prefix("url(#")
                        .and_then(|s| s.strip_suffix(')'))
                        .context("only local url(#id) references are allowed in SVG")?;
                    ensure!(
                        is_local_id(target)
                            && match a.name() {
                                "fill" | "stroke" => local_paints.contains(target),
                                "clip-path" => local_clips.contains(target),
                                _ => false,
                            },
                        "unresolved or disallowed SVG reference {}",
                        a.value()
                    );
                }
            }
        }
    }
    let opt = Options {
        image_href_resolver: ImageHrefResolver {
            resolve_data: Box::new(|_, _, _| None),
            resolve_string: Box::new(|_, _| None),
        },
        ..Options::default()
    };
    let tree = Tree::from_str(source, &opt)?;
    let size = tree.size().to_int_size();
    ensure!(
        size.width() <= 8192
            && size.height() <= 8192
            && u64::from(size.width()) * u64::from(size.height()) <= 16_777_216,
        "SVG dimensions exceed budget"
    );
    ensure!(!tree.root().children().is_empty(), "empty SVG");
    Ok(tree)
}
pub fn draw_svg_tree(
    tree: &resvg::usvg::Tree,
    size: [f32; 2],
    transform: tiny_skia::Transform,
    canvas: &mut tiny_skia::Pixmap,
) {
    resvg::render(
        tree,
        transform.pre_scale(
            size[0] / tree.size().width(),
            size[1] / tree.size().height(),
        ),
        &mut canvas.as_mut(),
    );
}
pub fn draw_svg(
    bytes: &[u8],
    size: [f32; 2],
    transform: tiny_skia::Transform,
    canvas: &mut tiny_skia::Pixmap,
) -> Result<()> {
    let tree = svg(bytes)?;
    draw_svg_tree(&tree, size, transform, canvas);
    Ok(())
}

/// Normalize still JPEGs once at authoring time. Playback uses existing PNG assets.
pub fn still_image(bytes: Vec<u8>) -> Result<Vec<u8>> {
    use jpeg_decoder::{Decoder, PixelFormat};
    if !bytes.starts_with(&[0xff, 0xd8]) {
        ensure!(
            !footage::is_video(&bytes) && !cel::is_cel(&bytes),
            "expected a still image"
        );
        return Ok(bytes);
    }
    let mut decoder = Decoder::new(bytes.as_slice());
    decoder.set_max_decoding_buffer_size(64 * 1024 * 1024);
    decoder.read_info()?;
    let info = decoder.info().context("missing JPEG dimensions")?;
    let (w, h) = (u32::from(info.width), u32::from(info.height));
    ensure!(
        (1..=8192).contains(&w) && (1..=8192).contains(&h) && w * h <= 16_777_216,
        "JPEG dimensions exceed budget"
    );
    let channels = match info.pixel_format {
        PixelFormat::RGB24 => 3,
        PixelFormat::L8 => 1,
        _ => anyhow::bail!("use an RGB or grayscale JPEG"),
    };
    let pixels = decoder.decode()?;
    ensure!(
        pixels.len() == (w * h) as usize * channels,
        "inconsistent JPEG dimensions"
    );
    let mut pix = tiny_skia::Pixmap::new(w, h).context("invalid JPEG dimensions")?;
    for (dst, src) in pix
        .data_mut()
        .chunks_exact_mut(4)
        .zip(pixels.chunks_exact(channels))
    {
        if channels == 1 {
            dst[..3].fill(src[0]);
        } else {
            dst[..3].copy_from_slice(src);
        }
        dst[3] = 255;
    }
    Ok(pix.encode_png()?)
}

/// Measure a caption run with the same shaper and bundled font as playback.
pub fn advance_em(alias: &str, text: &str) -> Result<f64> {
    let face = rustybuzz::Face::from_slice(font(alias)?, 0).context("font")?;
    let mut buf = rustybuzz::UnicodeBuffer::new();
    buf.push_str(text);
    buf.guess_segment_properties();
    let run = rustybuzz::shape(&face, &[], buf);
    Ok(run
        .glyph_positions()
        .iter()
        .map(|p| f64::from(p.x_advance))
        .sum::<f64>()
        / f64::from(face.units_per_em()))
}
