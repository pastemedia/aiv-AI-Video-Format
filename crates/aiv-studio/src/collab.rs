//! Show Bible visual board, human asset replacement, audio voice ingest,
//! Before/After semantic patch diff rendering, and Pro NLE timeline export helpers
//! for Omega AIV Studio.
use aiv_assets::Assets;
use aiv_compiler::Project;
use aiv_container::MIB;
use anyhow::{Context, Result, bail, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write as _,
    fs,
    io::Write,
};

/// Build a visual data-URL thumbnail map for all renderable assets in Studio's pool.
pub(crate) fn pool_thumbnails(pool: &Assets) -> BTreeMap<String, String> {
    let mut thumbs = BTreeMap::new();
    for (alias, bytes) in pool {
        if alias.starts_with('@') {
            continue;
        }
        if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WAVE" {
            continue;
        }
        if aiv_assets::footage::is_video(bytes) || aiv_assets::mesh::is_mesh(bytes) {
            continue;
        }
        if aiv_assets::cel::is_cel(bytes) {
            if let Ok(png) = aiv_assets::cel::frame_png(bytes, 0) {
                thumbs.insert(
                    alias.clone(),
                    format!("data:image/png;base64,{}", STANDARD.encode(png)),
                );
            }
        } else if aiv_assets::is_png(bytes) {
            thumbs.insert(
                alias.clone(),
                format!("data:image/png;base64,{}", STANDARD.encode(bytes)),
            );
        } else if bytes.len() <= 512 * 1024
            && let Ok(svg) = std::str::from_utf8(bytes)
            && svg.trim_start().starts_with('<')
        {
            thumbs.insert(
                alias.clone(),
                format!(
                    "data:image/svg+xml;base64,{}",
                    STANDARD.encode(svg.as_bytes())
                ),
            );
        }
    }
    thumbs
}

/// Inspect the current project's extracted Show Bible merged with any imported Show Bible components.
pub(crate) fn inspect_bible(
    project: &Project,
    pool: &Assets,
    imported_components: &BTreeMap<String, Value>,
) -> Result<Value> {
    let extracted = aiv_compiler::story::library::extract_from_project(project, None)?;
    let pretty = serde_json::to_string(&extracted)?;
    let mut summary = aiv_compiler::story::library::inspect(&pretty)?;

    // Merge imported Show Bible components into the catalog list for 1-click placement.
    let mut comp_entries: Vec<Value> = summary["catalog"]["components"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let mut seen: BTreeSet<String> = comp_entries
        .iter()
        .filter_map(|c| c.get("id").and_then(Value::as_str).map(str::to_owned))
        .collect();
    for (id, comp) in imported_components {
        if seen.insert(id.clone()) {
            let parts: Vec<Value> = comp
                .get("layers")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(|l| l.get("id").and_then(Value::as_str).map(|s| json!(s)))
                        .collect()
                })
                .unwrap_or_default();
            comp_entries.push(json!({"id": id, "parts": parts, "imported": true}));
        }
    }
    summary["catalog"]["components"] = Value::Array(comp_entries.clone());
    summary["counts"]["components"] = json!(comp_entries.len());

    let audio_aliases: Vec<String> = pool
        .iter()
        .filter(|(_, b)| b.len() >= 12 && &b[0..4] == b"RIFF" && &b[8..12] == b"WAVE")
        .map(|(k, _)| k.clone())
        .collect();
    let mesh_assets: Vec<Value> = pool
        .iter()
        .filter(|(_, b)| aiv_assets::mesh::is_mesh(b))
        .filter_map(|(k, b)| {
            let info = aiv_assets::mesh::inspect(b).ok()?;
            Some(json!({
                "alias": k,
                "vertices": info.vertices,
                "triangles": info.triangles,
                "materials": info.materials,
            }))
        })
        .collect();

    Ok(json!({
        "summary": summary,
        "thumbnails": pool_thumbnails(pool),
        "audio_assets": audio_aliases,
        "mesh_assets": mesh_assets,
    }))
}

/// Import a Show Bible JSON into Studio's asset pool and component registry.
pub(crate) fn import_bible(
    raw: &[u8],
    pool: &mut Assets,
    imported_components: &mut BTreeMap<String, Value>,
) -> Result<Value> {
    ensure!(
        raw.len() <= aiv_compiler::story::library::MAX_LIBRARY_BYTES,
        "Show Bible exceeds 8 MiB"
    );
    let text = std::str::from_utf8(raw).context("Show Bible must be UTF-8 JSON")?;
    let summary = aiv_compiler::story::library::inspect(text)?;
    let parsed: Value = serde_json::from_str(text)?;
    let obj = parsed
        .as_object()
        .context("Show Bible must be a JSON object")?;

    let mut total_bytes: usize = pool.values().map(Vec::len).sum();
    let mut added_art = 0usize;
    let mut added_cels = 0usize;
    let mut added_meshes = 0usize;
    let mut added_components = 0usize;

    if let Some(arr) = obj.get("art").and_then(Value::as_array) {
        for (i, item) in arr.iter().enumerate() {
            let m = item
                .as_object()
                .with_context(|| format!("art[{i}] must be an object"))?;
            let alias = aiv_language::id(
                m.get("id")
                    .and_then(Value::as_str)
                    .with_context(|| format!("art[{i}].id missing"))?,
            )?;
            let bytes = if let Some(svg) = m.get("svg").and_then(Value::as_str) {
                aiv_assets::svg(svg.as_bytes())
                    .with_context(|| format!("art[{i}] invalid SVG '{alias}'"))?;
                svg.as_bytes().to_vec()
            } else if let Some(png_b64) = m.get("png").and_then(Value::as_str) {
                let decoded = STANDARD
                    .decode(png_b64)
                    .with_context(|| format!("art[{i}] invalid base64 PNG '{alias}'"))?;
                ensure!(aiv_assets::is_png(&decoded), "art[{i}] expected PNG bytes");
                decoded
            } else {
                bail!("art[{i}] missing svg or png");
            };
            if let Some(existing) = pool.get(&alias)
                && existing == &bytes
            {
                continue;
            }
            total_bytes += bytes.len();
            ensure!(total_bytes <= 384 * MIB, "Studio asset budget exceeded");
            pool.insert(alias, bytes);
            added_art += 1;
        }
    }

    if let Some(arr) = obj.get("cels").and_then(Value::as_array) {
        for (i, item) in arr.iter().enumerate() {
            let m = item
                .as_object()
                .with_context(|| format!("cels[{i}] must be an object"))?;
            let alias = aiv_language::id(
                m.get("id")
                    .and_then(Value::as_str)
                    .with_context(|| format!("cels[{i}].id missing"))?,
            )?;
            let frames = m
                .get("frames")
                .and_then(Value::as_array)
                .with_context(|| format!("cels[{i}].frames missing"))?;
            ensure!(!frames.is_empty(), "cels[{i}] has no frames");
            let mut raw_frames = Vec::with_capacity(frames.len());
            for (fi, f) in frames.iter().enumerate() {
                let s = f
                    .as_str()
                    .with_context(|| format!("cels[{i}].frames[{fi}] must be a string"))?
                    .trim();
                let bytes = if s.starts_with('<') {
                    aiv_assets::svg(s.as_bytes())
                        .with_context(|| format!("cels[{i}].frames[{fi}] invalid SVG"))?;
                    s.as_bytes().to_vec()
                } else if let Some(found) = pool.get(s) {
                    found.clone()
                } else {
                    let dec = STANDARD.decode(s).with_context(|| {
                        format!("cels[{i}].frames[{fi}] invalid alias or base64 PNG")
                    })?;
                    ensure!(
                        aiv_assets::is_png(&dec),
                        "cels[{i}].frames[{fi}] expected PNG"
                    );
                    dec
                };
                raw_frames.push(bytes);
            }
            let sz = if let Some(sz_arr) = m.get("size").and_then(Value::as_array)
                && sz_arr.len() == 2
            {
                [
                    sz_arr[0].as_u64().context("cel width")? as u32,
                    sz_arr[1].as_u64().context("cel height")? as u32,
                ]
            } else {
                aiv_assets::image_size(&raw_frames[0])?
            };
            let fps = m.get("fps").and_then(Value::as_u64).unwrap_or(12) as u32;
            let looping = m.get("loop").and_then(Value::as_bool).unwrap_or(false);
            let refs: Vec<&[u8]> = raw_frames.iter().map(Vec::as_slice).collect();
            let encoded = aiv_assets::cel::encode_frames_mixed(&refs, sz, [fps, 1], looping)?;
            total_bytes += encoded.len();
            ensure!(total_bytes <= 384 * MIB, "Studio asset budget exceeded");
            pool.insert(alias, encoded);
            added_cels += 1;
        }
    }

    let parse_hex_opt = |m: &serde_json::Map<String, Value>, k: &str| -> Result<Option<[u8; 3]>> {
        let Some(s) = m.get(k).and_then(Value::as_str).map(str::trim) else {
            return Ok(None);
        };
        if s.is_empty() {
            return Ok(None);
        }
        let h = s.strip_prefix('#').unwrap_or(s);
        ensure!(
            h.len() == 6 && h.bytes().all(|b| b.is_ascii_hexdigit()),
            "expected #RRGGBB color for {k}"
        );
        let v = u32::from_str_radix(h, 16)?;
        Ok(Some([(v >> 16) as u8, (v >> 8) as u8, v as u8]))
    };

    if let Some(arr) = obj.get("meshes").and_then(Value::as_array) {
        for (i, item) in arr.iter().enumerate() {
            let m = item
                .as_object()
                .with_context(|| format!("meshes[{i}] must be an object"))?;
            let alias = aiv_language::id(
                m.get("id")
                    .and_then(Value::as_str)
                    .with_context(|| format!("meshes[{i}].id missing"))?,
            )?;
            let encoded = if let Some(b64) = m.get("aivmesh").and_then(Value::as_str) {
                let raw = STANDARD
                    .decode(b64)
                    .with_context(|| format!("meshes[{i}] invalid base64 aivmesh"))?;
                aiv_assets::mesh::decode(&raw)?;
                raw
            } else if let Some(obj_text) = m.get("obj").and_then(Value::as_str) {
                let mut mat = aiv_assets::mesh::MeshMaterial::default();
                if let Some(base) = parse_hex_opt(m, "color")? {
                    mat.base_rgb = base;
                    mat.shade_rgb = [
                        (u16::from(base[0]) * 55 / 100) as u8,
                        (u16::from(base[1]) * 52 / 100) as u8,
                        (u16::from(base[2]) * 64 / 100) as u8,
                    ];
                }
                if let Some(ow) = m.get("outlineWidth").and_then(Value::as_f64) {
                    mat.outline_width = (ow as f32).clamp(0.0, 12.0);
                }
                let mesh = aiv_assets::mesh::parse_obj(obj_text, mat)?;
                aiv_assets::mesh::encode(&mesh)?
            } else if let Some(preset) = m.get("preset").and_then(Value::as_str) {
                let mut mesh = aiv_assets::mesh::preset(
                    preset,
                    parse_hex_opt(m, "color")?,
                    parse_hex_opt(m, "accent")?,
                )?;
                if let Some(ow) = m.get("outlineWidth").and_then(Value::as_f64) {
                    let w = (ow as f32).clamp(0.0, 12.0);
                    for mat in &mut mesh.materials {
                        mat.outline_width = w;
                    }
                }
                aiv_assets::mesh::encode(&mesh)?
            } else {
                bail!("meshes[{i}] requires preset, obj, or aivmesh");
            };
            if let Some(existing) = pool.get(&alias)
                && existing == &encoded
            {
                continue;
            }
            total_bytes += encoded.len();
            ensure!(total_bytes <= 384 * MIB, "Studio asset budget exceeded");
            pool.insert(alias, encoded);
            added_meshes += 1;
        }
    }

    if let Some(arr) = obj.get("components").and_then(Value::as_array) {
        for (i, comp) in arr.iter().enumerate() {
            let id = aiv_language::id(
                comp.get("id")
                    .and_then(Value::as_str)
                    .with_context(|| format!("components[{i}].id missing"))?,
            )?;
            imported_components.insert(id, comp.clone());
            added_components += 1;
        }
    }

    Ok(json!({
        "ok": true,
        "name": summary["name"],
        "imported_art": added_art,
        "imported_cels": added_cels,
        "imported_meshes": added_meshes,
        "imported_components": added_components,
    }))
}

fn find_scene_end_line(lines: &[&str], scene_id: &str) -> Result<usize> {
    let mut in_scene = false;
    let mut depth = 0usize;
    for (idx, raw) in lines.iter().enumerate() {
        let trimmed = raw.split("//").next().unwrap_or(raw).trim();
        let mut parts = trimmed.split_whitespace();
        let Some(head) = parts.next() else {
            continue;
        };
        if !in_scene {
            if head.eq_ignore_ascii_case("Scene") && parts.next() == Some(scene_id) {
                in_scene = true;
                depth = 1;
            }
        } else if head.eq_ignore_ascii_case("Object") {
            depth += 1;
        } else if head.eq_ignore_ascii_case("End") {
            depth -= 1;
            if depth == 0 {
                return Ok(idx);
            }
        }
    }
    bail!("scene '{scene_id}' not found in source")
}

/// Insert a reusable Show Bible component instance directly into a scene in `video.txt`.
pub(crate) fn place_component_in_source(
    project: &Project,
    imported_components: &BTreeMap<String, Value>,
    component_id: &str,
    scene_id: &str,
    center: [f64; 2],
) -> Result<(String, String)> {
    let comp = if let Some(c) = imported_components.get(component_id) {
        c.clone()
    } else {
        let extracted = aiv_compiler::story::library::extract_from_project(project, None)?;
        extracted["components"]
            .as_array()
            .and_then(|arr| {
                arr.iter()
                    .find(|c| c.get("id").and_then(Value::as_str) == Some(component_id))
            })
            .cloned()
            .with_context(|| format!("unknown Show Bible component '{component_id}'"))?
    };

    let scene = project
        .movie
        .scenes
        .iter()
        .find(|s| s.id == scene_id)
        .with_context(|| format!("unknown scene '{scene_id}'"))?;
    let existing: BTreeSet<&str> = scene.nodes.iter().map(|n| n.id.as_str()).collect();
    let mut inst_id = aiv_language::id(component_id)?;
    if existing.contains(inst_id.as_str()) {
        let mut n = 2usize;
        loop {
            let cand = format!("{inst_id}_{n}");
            if !existing.contains(cand.as_str()) {
                inst_id = cand;
                break;
            }
            n += 1;
        }
    }

    let layers = comp
        .get("layers")
        .and_then(Value::as_array)
        .context("component missing layers")?;

    let mut block = String::new();
    writeln!(block, "  Object {inst_id} group")?;
    writeln!(block, "    Center: {},{}", center[0], center[1])?;
    writeln!(block, "    Composite: true")?;
    writeln!(block, "  End")?;

    for (i, layer) in layers.iter().enumerate() {
        let obj = layer.as_object().context("layer must be an object")?;
        let raw_id = obj
            .get("id")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .unwrap_or_else(|| format!("part{}", i + 1));
        let clean_part = aiv_language::id(&raw_id)?;
        let child_id = format!("{inst_id}__{clean_part}");
        let raw_kind = obj.get("kind").and_then(Value::as_str).unwrap_or("rect");
        let aiv_kind = match raw_kind {
            "group" => "group",
            "text" => "text",
            "image" => "image",
            "mesh" => "mesh",
            "circle" => "circle",
            _ => "rect",
        };
        let c_arr = obj
            .get("center")
            .and_then(Value::as_array)
            .and_then(|a| Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?]))
            .unwrap_or([0.0, 0.0]);
        let parent_id = match obj.get("parent").and_then(Value::as_str) {
            Some(p) => format!("{inst_id}__{}", aiv_language::id(p)?),
            None => inst_id.clone(),
        };
        writeln!(block, "  Object {child_id} {aiv_kind}")?;
        writeln!(block, "    Center: {},{}", c_arr[0], c_arr[1])?;
        writeln!(block, "    Parent: {parent_id}")?;
        if let Some(depth) = obj.get("depth").and_then(Value::as_i64)
            && depth != 0
        {
            writeln!(block, "    Layer: {depth}")?;
        }
        if let Some(piv) = obj
            .get("pivot")
            .and_then(Value::as_array)
            .and_then(|a| Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?]))
            && aiv_kind != "group"
        {
            writeln!(block, "    Pivot: {},{}", piv[0], piv[1])?;
        }
        if aiv_kind == "group" && obj.get("composite").and_then(Value::as_bool) == Some(true) {
            writeln!(block, "    Composite: true")?;
        }
        match aiv_kind {
            "image" | "mesh" => {
                let sz = obj
                    .get("size")
                    .and_then(Value::as_array)
                    .and_then(|a| Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?]))
                    .unwrap_or([120.0, 120.0]);
                let asset = obj
                    .get("asset")
                    .and_then(Value::as_str)
                    .with_context(|| format!("{aiv_kind} layer missing asset"))?;
                writeln!(block, "    Size: {},{}", sz[0], sz[1])?;
                writeln!(block, "    Asset: {}", aiv_language::id(asset)?)?;
            }
            "circle" => {
                let r = obj.get("radius").and_then(Value::as_f64).unwrap_or(24.0);
                writeln!(block, "    Radius: {r}px")?;
                let col = obj
                    .get("color")
                    .and_then(Value::as_str)
                    .unwrap_or("#FFFFFF");
                writeln!(block, "    Color: {col}")?;
            }
            "text" => {
                let txt = obj.get("text").and_then(Value::as_str).unwrap_or("Text");
                let font = obj.get("font").and_then(Value::as_f64).unwrap_or(36.0);
                let col = obj
                    .get("color")
                    .and_then(Value::as_str)
                    .unwrap_or("#FFFFFF");
                writeln!(block, "    Text: {}", serde_json::to_string(txt)?)?;
                writeln!(block, "    FontSize: {font}px")?;
                if let Some(fam) = obj.get("fontFamily").and_then(Value::as_str) {
                    let trimmed = fam.trim();
                    if let Some(tail) = trimmed.strip_prefix('@') {
                        if matches!(tail, "Latin" | "Bengali" | "Devanagari" | "MeeteiMayek") {
                            writeln!(block, "    Font: @{tail}")?;
                        }
                    } else if let Ok(clean) = aiv_language::id(trimmed) {
                        writeln!(block, "    Font: {clean}")?;
                    }
                }
                writeln!(block, "    Color: {col}")?;
            }
            "rect" => {
                let sz = obj
                    .get("size")
                    .and_then(Value::as_array)
                    .and_then(|a| Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?]))
                    .unwrap_or([80.0, 80.0]);
                writeln!(block, "    Size: {},{}", sz[0], sz[1])?;
                if matches!(
                    raw_kind,
                    "ellipse" | "pill" | "triangle" | "diamond" | "hexagon" | "star" | "light"
                ) {
                    writeln!(block, "    Form: {raw_kind}")?;
                }
                let col = obj
                    .get("color")
                    .and_then(Value::as_str)
                    .unwrap_or("#FFFFFF");
                writeln!(block, "    Color: {col}")?;
            }
            _ => {}
        }
        if let Some(mask) = obj.get("mask").and_then(Value::as_str) {
            writeln!(block, "    Mask: {}", aiv_language::id(mask)?)?;
        }
        if let Some(clip) = obj.get("clip").and_then(Value::as_array)
            && clip.len() == 4
        {
            writeln!(block, "    Clip: {}", serde_json::to_string(clip)?)?;
        }
        if let Some(blend) = obj.get("blend").and_then(Value::as_str) {
            writeln!(block, "    Blend: {}", aiv_language::id(blend)?)?;
        }
        if let Some(fx) = obj.get("fx") {
            writeln!(block, "    Fx: {}", serde_json::to_string(fx)?)?;
        }
        if let Some(step) = obj.get("stepFrames").and_then(Value::as_u64) {
            writeln!(block, "    Step: {step}")?;
        }
        for (json_key, aiv_key, def) in [
            ("rotation", "Rotation", 0.0),
            ("scale", "Scale", 1.0),
            ("opacity", "Opacity", 1.0),
            ("scaleX", "ScaleX", 1.0),
            ("scaleY", "ScaleY", 1.0),
            ("shearX", "ShearX", 0.0),
            ("shearY", "ShearY", 0.0),
            ("blur", "Blur", 0.0),
            ("z3d", "Z", 0.0),
            ("rotX", "RotX", 0.0),
            ("rotY", "RotY", 0.0),
        ] {
            if let Some(v) = obj.get(json_key).and_then(Value::as_f64)
                && (v - def).abs() > 1e-6
            {
                writeln!(block, "    {aiv_key}: {v}")?;
            }
        }
        writeln!(block, "  End")?;
    }

    let mut lines: Vec<&str> = project.source.lines().collect();
    let end_idx = find_scene_end_line(&lines, scene_id)?;
    let mut new_source = String::new();
    for line in &lines[..end_idx] {
        new_source.push_str(line);
        new_source.push('\n');
    }
    new_source.push_str(&block);
    for line in &lines[end_idx..] {
        new_source.push_str(line);
        new_source.push('\n');
    }
    lines.clear();
    Ok((new_source, inst_id))
}

/// Normalize uploaded or browser-recorded voice audio into 48 kHz PCM16 stereo WAV.
pub(crate) fn ingest_audio_bytes(alias: &str, bytes: &[u8]) -> Result<(Vec<u8>, u64)> {
    let clean = aiv_language::id(alias)?;
    let dir = tempfile::tempdir()?;
    let ext = if bytes.starts_with(b"RIFF") {
        "wav"
    } else if bytes.starts_with(b"\x1A\x45\xDF\xA3") {
        "webm"
    } else if bytes.starts_with(b"OggS") {
        "ogg"
    } else if bytes.starts_with(b"fLaC") {
        "flac"
    } else if bytes.starts_with(b"ID3")
        || (bytes.len() >= 2 && bytes[0] == 0xFF && (bytes[1] & 0xE0) == 0xE0)
    {
        "mp3"
    } else {
        "audio"
    };
    let src_path = dir.path().join(format!("input.{ext}"));
    let mut f = fs::File::create(&src_path)?;
    f.write_all(bytes)?;
    drop(f);
    let out_wav = dir.path().join(format!("{clean}.wav"));
    aiv_export::ingest::ingest_voice(
        &src_path,
        &out_wav,
        &aiv_export::ingest::VoiceIngestOptions {
            alias: clean,
            captions: None,
            speaker: None,
            canvas: [1280, 720],
            generator: Some("human-studio".into()),
            model: None,
            prompt: None,
        },
    )?;
    let wav_bytes = fs::read(&out_wav)?;
    let ticks = aiv_audio::parse(&wav_bytes)?.frames();
    Ok((wav_bytes, ticks))
}

/// Export timeline-only FCPXML 1.10 or OpenTimelineIO (.otio) bytes directly for Studio download.
pub(crate) fn export_nle_bytes(project: &Project, format: &str) -> Result<(&'static str, Vec<u8>)> {
    let dir = tempfile::tempdir()?;
    let opts = aiv_export::nle::NleOptions {
        render_media: false,
        size: None,
    };
    match format {
        "fcpxml" => {
            let out = dir.path().join("timeline.fcpxml");
            aiv_export::nle::export_fcpxml(project, &out, &opts)?;
            Ok(("application/xml; charset=utf-8", fs::read(&out)?))
        }
        "otio" => {
            let out = dir.path().join("timeline.otio");
            aiv_export::nle::export_otio(project, &out, &opts)?;
            Ok(("application/json; charset=utf-8", fs::read(&out)?))
        }
        _ => bail!("unsupported NLE format '{format}' (use fcpxml or otio)"),
    }
}

/// Compute downsampled peak waveform envelopes (`0..=1`) for all audio assets used in the project.
pub(crate) fn audio_waveforms(project: &Project, pool: &Assets, bins: usize) -> Value {
    let bins = bins.clamp(32, 1024);
    let mut asset_peaks = serde_json::Map::new();
    let mut aliases = BTreeSet::new();
    for c in &project.movie.audio {
        aliases.insert(c.asset.as_str());
    }
    for s in &project.movie.scenes {
        for c in &s.audio {
            aliases.insert(c.asset.as_str());
        }
    }
    for alias in aliases {
        let Some(bytes) = project.assets.get(alias).or_else(|| pool.get(alias)) else {
            continue;
        };
        let Ok(wav) = aiv_audio::parse(bytes) else {
            continue;
        };
        let frames = wav.frames();
        if frames == 0 {
            continue;
        }
        let mut peaks = Vec::with_capacity(bins);
        for b in 0..bins {
            let f0 = (b as u64) * frames / (bins as u64);
            let f1 = (((b + 1) as u64) * frames / (bins as u64))
                .max(f0 + 1)
                .min(frames);
            let rms = wav.rms(f0, f1);
            let norm = (((rms * std::f64::consts::SQRT_2).min(1.0)) * 1000.0).round() / 1000.0;
            peaks.push(json!(norm));
        }
        asset_peaks.insert(
            alias.to_owned(),
            json!({
                "ticks": wav.frames(),
                "peaks": peaks,
            }),
        );
    }
    json!({
        "bins": bins,
        "duration": project.movie.duration,
        "assets": asset_peaks,
    })
}

/// Bake a deterministic 12fps anime mouth `.aivcel` flipbook from TTS viseme cues.
pub(crate) fn bake_mouth_cel(
    visemes: &[aiv_audio::tts::VisemeCue],
    duration_sec: f64,
) -> Result<Vec<u8>> {
    let fps = 12u32;
    let total = ((duration_sec.max(0.25) * f64::from(fps)).ceil() as usize).clamp(2, 600);
    let mut frames: Vec<&[u8]> = Vec::with_capacity(total);
    for f in 0..total {
        let t = (f as f64 + 0.5) / f64::from(fps);
        let vis = visemes
            .iter()
            .find(|c| t >= c.start_sec && t < c.end_sec)
            .map(|c| c.viseme)
            .unwrap_or("closed");
        let svg: &'static [u8] = match vis {
            "A" => br##"<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 96 64'><path d='M12 16 Q48 10 84 16 Q80 54 48 56 Q16 54 12 16 Z' fill='#6D1426' stroke='#1B0D16' stroke-width='4.5' stroke-linejoin='round'/><path d='M18 18 Q48 14 78 18 L74 28 Q48 30 22 28 Z' fill='#FFFFFF'/><path d='M28 45 Q48 35 68 45 Q60 54 48 54 Q36 54 28 45 Z' fill='#E46278'/></svg>"##,
            "E" => br##"<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 96 64'><path d='M10 20 Q48 14 86 20 Q82 44 48 46 Q14 44 10 20 Z' fill='#6D1426' stroke='#1B0D16' stroke-width='4.5' stroke-linejoin='round'/><path d='M16 21 Q48 18 80 21 L77 30 Q48 32 19 30 Z' fill='#FFFFFF'/><path d='M24 39 Q48 34 72 39 Q62 44 48 44 Q34 44 24 39 Z' fill='#E46278'/></svg>"##,
            "I" => br##"<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 96 64'><path d='M14 26 Q48 22 82 26 Q78 40 48 40 Q18 40 14 26 Z' fill='#FFFFFF' stroke='#1B0D16' stroke-width='4.5' stroke-linejoin='round'/><line x1='22' y1='32' x2='74' y2='32' stroke='#C8B8C2' stroke-width='2'/></svg>"##,
            "O" => br##"<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 96 64'><ellipse cx='48' cy='34' rx='22' ry='21' fill='#6D1426' stroke='#1B0D16' stroke-width='4.5'/><path d='M33 22 Q48 18 63 22 L60 28 Q48 29 36 28 Z' fill='#FFFFFF'/><path d='M35 46 Q48 39 61 46 Q55 53 48 53 Q41 53 35 46 Z' fill='#E46278'/></svg>"##,
            "U" => br##"<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 96 64'><ellipse cx='48' cy='34' rx='15' ry='14' fill='#6D1426' stroke='#1B0D16' stroke-width='4.5'/><path d='M39 42 Q48 37 57 42 Q53 46 48 46 Q43 46 39 42 Z' fill='#E46278'/></svg>"##,
            _ => br##"<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 96 64'><path d='M16 32 Q48 38 80 28' fill='none' stroke='#1B0D16' stroke-width='5' stroke-linecap='round'/></svg>"##,
        };
        frames.push(svg);
    }
    aiv_assets::cel::encode_frames_mixed(&frames, [96, 64], [fps, 1], false)
}
