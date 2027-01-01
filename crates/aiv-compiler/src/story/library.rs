//! Reusable cross-video Show Bible / Asset Libraries (`"libraries": [...]`).
//!
//! Lets AI models and human creators author characters, props, sets, artwork,
//! cel sequences, rigs, environments, and looks ONCE in a portable Show Bible
//! JSON and reuse them across unlimited shots and episodes without duplicating
//! definitions. All resolution happens strictly at authoring time; compiled
//! `.aiv` containers remain 100% self-contained, inert, and deterministic.
use super::cinema;
use crate::Project;
use aiv_ir::{Node, Shape};
use anyhow::{Context, Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};

pub const MAX_LIBRARIES: usize = 16;
pub const MAX_LIBRARY_DEPTH: usize = 4;
pub const MAX_LIBRARY_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_MERGED_STORY_BYTES: usize = 16 * 1024 * 1024;

/// Top-level array sections whose items are keyed by their `"id"` field.
const ARRAY_SECTIONS: &[&str] = &[
    "art",
    "cels",
    "components",
    "rigs",
    "motions",
    "characters",
    "wardrobes",
    "facePresets",
    "routines",
    "environments",
    "styles",
    "looks",
    "tweens",
    "presets",
    "templates",
    "audioPresets",
    "cloth",
    "fluidFx",
    "meshes",
    "sfx",
    "music",
    "tts",
];

/// Top-level object-map sections merged by property name.
const MAP_SECTIONS: &[&str] = &["profiles"];

/// Library metadata keys allowed at the top level of a Show Bible JSON.
const LIBRARY_META_KEYS: &[&str] = &["name", "description", "version", "provenance", "libraries"];

/// Storyboard-only keys silently ignored when importing a storyboard directly as a library.
const IGNORED_STORY_KEYS: &[&str] = &[
    "title",
    "size",
    "fps",
    "bpm",
    "scenes",
    "screenplay",
    "directions",
    "audio",
    "media",
    "objects",
    "recipes",
    "devices",
    "voices",
    "illustration",
];

pub(super) struct MergedStory {
    pub json: String,
    pub used_libraries: bool,
    pub library_art: BTreeSet<String>,
    pub library_cels: BTreeSet<String>,
}

/// Validate a library reference name inside JSON (`"libraries": [...]`).
/// Restricts names to a single safe filename or stem (no path separators or traversal).
pub fn validate_name(raw: &str) -> Result<String> {
    let trimmed = raw.trim();
    ensure!(
        !trimmed.is_empty() && trimmed.len() <= 128,
        "library name must be 1..=128 bytes"
    );
    ensure!(
        !trimmed.starts_with('.')
            && !trimmed.contains('/')
            && !trimmed.contains('\\')
            && !trimmed.contains("..")
            && !trimmed.chars().any(|c| c.is_control()),
        "library name '{trimmed}' must be a single safe filename or stem without path separators"
    );
    Ok(trimmed.to_owned())
}

/// Canonical deduplication key for a library filename/stem (case-insensitive, without `.json`).
pub fn canonical_key(name: &str) -> String {
    let base = std::path::Path::new(name)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(name)
        .trim();
    base.strip_suffix(".json")
        .or_else(|| base.strip_suffix(".JSON"))
        .unwrap_or(base)
        .to_ascii_lowercase()
}

fn validate_library_object(obj: &Map<String, Value>, label: &str) -> Result<()> {
    for key in obj.keys() {
        let allowed = LIBRARY_META_KEYS.contains(&key.as_str())
            || ARRAY_SECTIONS.contains(&key.as_str())
            || MAP_SECTIONS.contains(&key.as_str())
            || IGNORED_STORY_KEYS.contains(&key.as_str());
        ensure!(allowed, "library '{label}' has unknown field '{key}'");
    }
    Ok(())
}

#[derive(Default)]
struct Accumulator {
    arrays: BTreeMap<&'static str, Vec<(String, Value)>>,
    maps: BTreeMap<&'static str, Map<String, Value>>,
    loaded_keys: BTreeSet<String>,
    loaded_count: usize,
}

impl Accumulator {
    fn absorb_library(
        &mut self,
        label: &str,
        raw: &str,
        depth: usize,
        stack: &mut Vec<String>,
        load_library: &mut impl FnMut(&str) -> Result<String>,
    ) -> Result<()> {
        ensure!(
            depth <= MAX_LIBRARY_DEPTH,
            "library nesting exceeds maximum depth {MAX_LIBRARY_DEPTH}"
        );
        ensure!(
            raw.len() <= MAX_LIBRARY_BYTES,
            "library '{label}' exceeds 8 MiB budget"
        );
        let key = canonical_key(label);
        ensure!(
            !stack.contains(&key),
            "circular library import involving '{label}'"
        );
        if self.loaded_keys.contains(&key) {
            return Ok(());
        }
        self.loaded_count += 1;
        ensure!(
            self.loaded_count <= MAX_LIBRARIES,
            "maximum {MAX_LIBRARIES} libraries per storyboard"
        );

        let extracted = cinema::extract_input(raw)
            .with_context(|| format!("library '{label}' extract JSON"))?;
        let val: Value =
            serde_json::from_str(&extracted).with_context(|| format!("library '{label}' JSON"))?;
        let obj = val
            .as_object()
            .with_context(|| format!("library '{label}' must be a JSON object"))?;
        validate_library_object(obj, label)?;

        stack.push(key.clone());

        // Resolve nested libraries depth-first so outer libraries override inner ones.
        if let Some(nested) = obj.get("libraries") {
            let list = nested
                .as_array()
                .with_context(|| format!("library '{label}'.libraries must be an array"))?;
            for (i, item) in list.iter().enumerate() {
                let raw_name = item.as_str().with_context(|| {
                    format!("library '{label}'.libraries[{i}] must be a string")
                })?;
                let child = validate_name(raw_name)?;
                let child_key = canonical_key(&child);
                ensure!(
                    !stack.contains(&child_key),
                    "circular library import '{child}'"
                );
                if !self.loaded_keys.contains(&child_key) {
                    let child_raw = load_library(&child)
                        .with_context(|| format!("load library '{child}' from '{label}'"))?;
                    self.absorb_library(&child, &child_raw, depth + 1, stack, load_library)?;
                }
            }
        }

        // Merge array sections (reject duplicates within the same library; later library overrides earlier).
        for &section in ARRAY_SECTIONS {
            let Some(val) = obj.get(section) else {
                continue;
            };
            let arr = val
                .as_array()
                .with_context(|| format!("library '{label}'.{section} must be an array"))?;
            let mut local_ids = BTreeSet::new();
            let target = self.arrays.entry(section).or_default();
            for (i, entry) in arr.iter().enumerate() {
                let id = entry
                    .as_object()
                    .and_then(|m| m.get("id"))
                    .and_then(Value::as_str)
                    .with_context(|| {
                        format!("library '{label}'.{section}[{i}] missing string id")
                    })?;
                ensure!(
                    local_ids.insert(id.to_owned()),
                    "library '{label}' duplicate {section} id '{id}'"
                );
                if let Some(pos) = target.iter().position(|(existing, _)| existing == id) {
                    target[pos] = (id.to_owned(), entry.clone());
                } else {
                    target.push((id.to_owned(), entry.clone()));
                }
            }
        }

        // Merge map sections (profiles).
        for &section in MAP_SECTIONS {
            let Some(val) = obj.get(section) else {
                continue;
            };
            let map = val
                .as_object()
                .with_context(|| format!("library '{label}'.{section} must be an object"))?;
            let target = self.maps.entry(section).or_default();
            for (k, v) in map {
                target.insert(k.clone(), v.clone());
            }
        }

        stack.pop();
        self.loaded_keys.insert(key);
        Ok(())
    }
}

/// Resolve and merge any explicit extra libraries (e.g. CLI `--library`) plus any
/// `"libraries": [...]` declared inside the storyboard JSON.
/// Story-local definitions take precedence over library definitions with the same `"id"`.
pub(super) fn resolve_and_merge(
    input: &str,
    extra_libraries: &[(&str, &str)],
    mut load_library: impl FnMut(&str) -> Result<String>,
) -> Result<MergedStory> {
    ensure!(input.len() <= 1024 * 1024, "storyboard exceeds 1 MiB");
    let extracted = cinema::extract_input(input)?;
    let trimmed = extracted.trim();

    // Plain Cast scripts have no JSON wrapper; only merge if explicit extra_libraries exist.
    if super::directions::is_cast(trimmed) {
        if extra_libraries.is_empty() {
            return Ok(MergedStory {
                json: extracted,
                used_libraries: false,
                library_art: BTreeSet::new(),
                library_cels: BTreeSet::new(),
            });
        }
        let wrapped = json!({"title": "Screenplay", "directions": trimmed}).to_string();
        return resolve_and_merge(&wrapped, extra_libraries, load_library);
    }

    let mut val: Value = serde_json::from_str(trimmed).context("storyboard JSON")?;
    let Some(obj) = val.as_object_mut() else {
        return Ok(MergedStory {
            json: extracted,
            used_libraries: false,
            library_art: BTreeSet::new(),
            library_cels: BTreeSet::new(),
        });
    };

    let declared: Vec<String> = match obj.remove("libraries") {
        Some(v) => {
            let arr = v
                .as_array()
                .context("storyboard 'libraries' must be an array of strings")?;
            let mut out = Vec::with_capacity(arr.len());
            for (i, item) in arr.iter().enumerate() {
                let raw = item
                    .as_str()
                    .with_context(|| format!("libraries[{i}] must be a string"))?;
                out.push(validate_name(raw)?);
            }
            out
        }
        None => Vec::new(),
    };

    if extra_libraries.is_empty() && declared.is_empty() {
        return Ok(MergedStory {
            json: extracted,
            used_libraries: false,
            library_art: BTreeSet::new(),
            library_cels: BTreeSet::new(),
        });
    }

    let mut acc = Accumulator::default();
    let mut stack = Vec::new();
    for (label, raw) in extra_libraries {
        acc.absorb_library(label, raw, 0, &mut stack, &mut load_library)?;
    }
    for lib_name in &declared {
        let key = canonical_key(lib_name);
        if !acc.loaded_keys.contains(&key) {
            let raw =
                load_library(lib_name).with_context(|| format!("load library '{lib_name}'"))?;
            acc.absorb_library(lib_name, &raw, 0, &mut stack, &mut load_library)?;
        }
    }

    let mut library_art = BTreeSet::new();
    let mut library_cels = BTreeSet::new();

    for &section in ARRAY_SECTIONS {
        let Some(lib_items) = acc.arrays.remove(section) else {
            continue;
        };
        let story_items = match obj.remove(section) {
            Some(Value::Array(arr)) => arr,
            Some(other) => {
                // Restore invalid non-array so Story deserialization emits its exact error.
                obj.insert(section.to_owned(), other);
                continue;
            }
            None => Vec::new(),
        };
        let story_ids: BTreeSet<String> = story_items
            .iter()
            .filter_map(|v| v.as_object()?.get("id")?.as_str().map(str::to_owned))
            .collect();

        // Skip baking heavy procedural/audio library entries (cloth, fluidFx, meshes, sfx, music, tts)
        // that are not referenced anywhere in the target storyboard or its library components.
        let lazy_baked = matches!(
            section,
            "cloth" | "fluidFx" | "meshes" | "sfx" | "music" | "tts"
        );
        let ref_haystack = if lazy_baked {
            let mut hay = serde_json::to_string(&obj).unwrap_or_default();
            if let Some(comps) = acc.arrays.get("components") {
                for (_, c) in comps {
                    hay.push_str(&serde_json::to_string(c).unwrap_or_default());
                }
            }
            Some(hay)
        } else {
            None
        };

        let mut merged = Vec::with_capacity(lib_items.len() + story_items.len());
        for (id, item) in lib_items {
            if !story_ids.contains(&id) {
                if let Some(hay) = &ref_haystack {
                    let needle = format!("\"{id}\"");
                    let mouth_needle = item
                        .get("mouthAlias")
                        .and_then(|v| v.as_str())
                        .map(|m| format!("\"{m}\""));
                    let used = hay.contains(&needle)
                        || mouth_needle.as_deref().is_some_and(|m| hay.contains(m));
                    if !used {
                        continue;
                    }
                }
                if section == "art" {
                    library_art.insert(id.clone());
                } else if section == "cels" {
                    library_cels.insert(id.clone());
                }
                merged.push(item);
            }
        }
        merged.extend(story_items);
        obj.insert(section.to_owned(), Value::Array(merged));
    }

    for &section in MAP_SECTIONS {
        let Some(mut lib_map) = acc.maps.remove(section) else {
            continue;
        };
        if let Some(Value::Object(story_map)) = obj.remove(section) {
            for (k, v) in story_map {
                lib_map.insert(k, v);
            }
        }
        obj.insert(section.to_owned(), Value::Object(lib_map));
    }

    let json = serde_json::to_string(&val)?;
    ensure!(
        json.len() <= MAX_MERGED_STORY_BYTES,
        "merged storyboard with libraries exceeds 16 MiB"
    );
    Ok(MergedStory {
        json,
        used_libraries: true,
        library_art,
        library_cels,
    })
}

fn hex_color(c: u32) -> String {
    format!("#{:06X}", c & 0xFF_FFFF)
}

fn is_internal_group(id: &str) -> bool {
    matches!(id, "cameraView" | "cameraPan")
        || id.starts_with("cameraPlane")
        || id.starts_with("lensPlane")
}

fn strip_prefix_id<'a>(group_id: &str, child_id: &'a str) -> &'a str {
    let prefix = format!("{group_id}__");
    child_id.strip_prefix(&prefix).unwrap_or(child_id)
}

fn node_to_layer_json(
    node: &Node,
    root_group_id: &str,
    local_parent: Option<&str>,
    depth: i32,
) -> Option<Value> {
    let clean_id = strip_prefix_id(root_group_id, &node.id);
    let mut map = Map::new();
    map.insert("id".into(), json!(clean_id));
    if let Some(p) = local_parent {
        map.insert("parent".into(), json!(p));
    }
    match &node.shape {
        Shape::Group {} => {
            map.insert("kind".into(), json!("group"));
            if node.composite {
                map.insert("composite".into(), json!(true));
            }
        }
        Shape::Image { asset, size } => {
            map.insert("kind".into(), json!("image"));
            map.insert("asset".into(), json!(asset));
            map.insert("size".into(), json!([size[0], size[1]]));
        }
        Shape::Mesh { asset, size } => {
            map.insert("kind".into(), json!("mesh"));
            map.insert("asset".into(), json!(asset));
            map.insert("size".into(), json!([size[0], size[1]]));
        }
        Shape::Circle(r) => {
            map.insert("kind".into(), json!("circle"));
            map.insert("radius".into(), json!(r));
            map.insert("color".into(), json!(hex_color(node.color)));
        }
        Shape::Rect(size) => {
            let kind = node.form.as_deref().unwrap_or("rect");
            map.insert("kind".into(), json!(kind));
            map.insert("size".into(), json!([size[0], size[1]]));
            map.insert("color".into(), json!(hex_color(node.color)));
        }
        Shape::Text { value, size, font } => {
            map.insert("kind".into(), json!("text"));
            map.insert("text".into(), json!(value));
            map.insert("font".into(), json!(size));
            if !font.starts_with('@') {
                map.insert("fontFamily".into(), json!(font));
            }
            map.insert("color".into(), json!(hex_color(node.color)));
        }
    }
    map.insert("center".into(), json!([node.center[0], node.center[1]]));
    if let Some(pivot) = node.pivot {
        map.insert("pivot".into(), json!([pivot[0], pivot[1]]));
    }
    map.insert("depth".into(), json!(depth));
    if let Some(g) = node.gradient {
        map.insert("gradient".into(), json!(hex_color(g)));
    }
    if let Some(mask) = &node.mask {
        map.insert("mask".into(), json!(strip_prefix_id(root_group_id, mask)));
    }
    if let Some(clip) = node.clip {
        map.insert("clip".into(), json!(clip));
    }
    if let Some(blend) = &node.blend {
        map.insert("blend".into(), json!(blend));
    }
    if let Some(step) = node.step_frames {
        map.insert("stepFrames".into(), json!(step));
    }
    if let Some(fx) = &node.fx
        && let Ok(v) = serde_json::to_value(fx)
    {
        map.insert("fx".into(), v);
    }
    if let Some(typo) = &node.typography
        && let Ok(v) = serde_json::to_value(typo)
    {
        map.insert("typography".into(), v);
    }
    if let Some(shadow) = &node.shadow {
        map.insert(
            "shadow".into(),
            json!({
                "offset": [shadow.offset[0], shadow.offset[1]],
                "blur": shadow.blur,
                "color": hex_color(shadow.color),
                "opacity": shadow.opacity
            }),
        );
    }
    for (track_key, json_key, default_val) in [
        ("rotation", "rotation", 0.0),
        ("scale", "scale", 1.0),
        ("opacity", "opacity", 1.0),
        ("scale_x", "scaleX", 1.0),
        ("scale_y", "scaleY", 1.0),
        ("shear_x", "shearX", 0.0),
        ("shear_y", "shearY", 0.0),
        ("blur", "blur", 0.0),
        ("z", "z3d", 0.0),
        ("rot_x", "rotX", 0.0),
        ("rot_y", "rotY", 0.0),
    ] {
        if let Some(tr) = node.tracks.get(track_key)
            && (tr.initial - default_val).abs() > 1e-6
        {
            map.insert(json_key.into(), json!(tr.initial));
        }
    }
    Some(Value::Object(map))
}

/// Extract a portable, reusable Show Bible JSON from a compiled `.aiv` project.
/// Includes inline SVG/PNG `art`, lossless `cels`, 3D `meshes`, reconstructed multi-part `components`
/// from scene group hierarchies, and scene `looks`.
pub fn extract_from_project(project: &Project, name: Option<&str>) -> Result<Value> {
    let mut art = Vec::new();
    let mut cels = Vec::new();
    let mut meshes = Vec::new();

    for (alias, bytes) in &project.assets {
        if alias.starts_with('@') || aiv_assets::is_font(bytes) {
            continue;
        }
        // Skip WAV audio and MJPEG footage.
        if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WAVE" {
            continue;
        }
        if aiv_assets::footage::is_video(bytes) {
            continue;
        }
        if aiv_assets::mesh::is_mesh(bytes) {
            meshes.push(json!({
                "id": alias,
                "aivmesh": STANDARD.encode(bytes),
            }));
        } else if aiv_assets::cel::is_cel(bytes) {
            let info = aiv_assets::cel::inspect(bytes)?;
            let mut frames = Vec::with_capacity(info.frames as usize);
            for i in 0..info.frames as usize {
                let png = aiv_assets::cel::frame_png(bytes, i)?;
                frames.push(STANDARD.encode(png));
            }
            let fps = (info.fps[0] / info.fps[1].max(1)).max(1);
            cels.push(json!({
                "id": alias,
                "fps": fps,
                "size": [info.size[0], info.size[1]],
                "loop": info.looping,
                "frames": frames,
            }));
        } else if aiv_assets::is_png(bytes) {
            art.push(json!({
                "id": alias,
                "png": STANDARD.encode(bytes),
            }));
        } else if let Ok(svg) = std::str::from_utf8(bytes)
            && svg.trim_start().starts_with('<')
        {
            art.push(json!({
                "id": alias,
                "svg": svg,
            }));
        }
    }

    // Reconstruct reusable components from top-level Group hierarchies across scenes.
    let mut components = Vec::new();
    let mut seen_components = BTreeSet::new();
    let mut looks = Vec::new();
    let mut seen_looks = BTreeSet::new();

    for scene in &project.movie.scenes {
        if let Some(grade) = &scene.grade {
            let look_id = format!("{}_look", scene.id);
            if seen_looks.insert(look_id.clone()) {
                looks.push(json!({
                    "id": look_id,
                    "background": hex_color(scene.background),
                    "grade": grade,
                }));
            }
        }

        // Map parent -> ordered child indices.
        let mut children_by_parent: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
        for (idx, node) in scene.nodes.iter().enumerate() {
            if let Some(p) = &node.parent {
                children_by_parent.entry(p.as_str()).or_default().push(idx);
            }
        }

        for node in &scene.nodes {
            if !matches!(node.shape, Shape::Group {}) {
                continue;
            }
            if is_internal_group(&node.id) {
                continue;
            }
            // Only extract root-level (or camera-parented) groups as top-level components.
            if let Some(parent) = &node.parent
                && !is_internal_group(parent)
            {
                continue;
            }
            let Some(direct_children) = children_by_parent.get(node.id.as_str()) else {
                continue;
            };
            if direct_children.is_empty() || !seen_components.insert(node.id.clone()) {
                continue;
            }

            // Collect direct children and any nested descendants preserving true Layer depths.
            let mut layers = Vec::new();
            let mut queue: Vec<(usize, Option<String>)> =
                direct_children.iter().map(|&idx| (idx, None)).collect();
            let mut qpos = 0;
            while qpos < queue.len() {
                let (idx, local_parent) = queue[qpos].clone();
                qpos += 1;
                let child = &scene.nodes[idx];
                if let Some(layer_val) =
                    node_to_layer_json(child, &node.id, local_parent.as_deref(), child.layer as i32)
                {
                    layers.push(layer_val);
                }
                if let Some(grandkids) = children_by_parent.get(child.id.as_str()) {
                    let clean_parent = strip_prefix_id(&node.id, &child.id).to_owned();
                    for &gidx in grandkids {
                        queue.push((gidx, Some(clean_parent.clone())));
                    }
                }
            }

            if !layers.is_empty() {
                components.push(json!({
                    "id": node.id,
                    "layers": layers,
                }));
            }
        }
    }

    let bible_name = name.unwrap_or(&project.movie.title);
    let mut out = Map::new();
    out.insert("name".into(), json!(bible_name));
    out.insert(
        "description".into(),
        json!(format!(
            "Reusable Omega AIV Show Bible extracted from '{}'",
            project.movie.title
        )),
    );
    if !art.is_empty() {
        out.insert("art".into(), Value::Array(art));
    }
    if !cels.is_empty() {
        out.insert("cels".into(), Value::Array(cels));
    }
    if !meshes.is_empty() {
        out.insert("meshes".into(), Value::Array(meshes));
    }
    if !components.is_empty() {
        out.insert("components".into(), Value::Array(components));
    }
    if !looks.is_empty() {
        out.insert("looks".into(), Value::Array(looks));
    }
    Ok(Value::Object(out))
}

/// Extract a clean Show Bible JSON from a storyboard (or library) JSON string,
/// resolving any nested `"libraries"` references.
pub fn extract_from_story(
    raw_json: &str,
    extra_libraries: &[(&str, &str)],
    mut load_library: impl FnMut(&str) -> Result<String>,
    name: Option<&str>,
) -> Result<Value> {
    let extracted = cinema::extract_input(raw_json)?;
    let parsed: Value = serde_json::from_str(&extracted).context("storyboard or library JSON")?;
    let obj = parsed
        .as_object()
        .context("storyboard or library must be a JSON object")?;

    let title_fallback = obj
        .get("name")
        .or_else(|| obj.get("title"))
        .and_then(Value::as_str)
        .unwrap_or("Show Bible");
    let desc = obj
        .get("description")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .unwrap_or_else(|| {
            format!("Reusable Omega AIV Show Bible extracted from '{title_fallback}'")
        });

    let mut acc = Accumulator::default();
    let mut stack = Vec::new();
    for (label, raw) in extra_libraries {
        acc.absorb_library(label, raw, 0, &mut stack, &mut load_library)?;
    }
    acc.absorb_library(title_fallback, &extracted, 0, &mut stack, &mut load_library)?;

    let mut out = Map::new();
    out.insert("name".into(), json!(name.unwrap_or(title_fallback)));
    out.insert("description".into(), json!(desc));
    for &section in ARRAY_SECTIONS {
        if let Some(items) = acc.arrays.remove(section)
            && !items.is_empty()
        {
            out.insert(
                section.to_owned(),
                Value::Array(items.into_iter().map(|(_, v)| v).collect()),
            );
        }
    }
    for &section in MAP_SECTIONS {
        if let Some(map) = acc.maps.remove(section)
            && !map.is_empty()
        {
            out.insert(section.to_owned(), Value::Object(map));
        }
    }
    Ok(Value::Object(out))
}

/// Inspect a Show Bible (or storyboard) JSON and return a structured catalog of every
/// reusable asset, cel, component (including overridable part IDs), rig, character,
/// environment, look, and preset.
pub fn inspect(raw_json: &str) -> Result<Value> {
    let extracted = cinema::extract_input(raw_json)?;
    let parsed: Value = serde_json::from_str(&extracted).context("library JSON")?;
    let obj = parsed
        .as_object()
        .context("library must be a JSON object")?;
    validate_library_object(obj, "library")?;

    let name = obj
        .get("name")
        .or_else(|| obj.get("title"))
        .and_then(Value::as_str)
        .unwrap_or("Unnamed Library");
    let description = obj.get("description").and_then(Value::as_str).unwrap_or("");

    let mut counts = Map::new();
    let mut catalog = Map::new();

    if let Some(arr) = obj.get("art").and_then(Value::as_array) {
        let items: Vec<Value> = arr
            .iter()
            .filter_map(|v| {
                let m = v.as_object()?;
                let id = m.get("id")?.as_str()?;
                let kind = if m.get("svg").is_some() {
                    "svg"
                } else if m.get("png").is_some() {
                    "png"
                } else {
                    "unknown"
                };
                Some(json!({"id": id, "format": kind}))
            })
            .collect();
        counts.insert("art".into(), json!(items.len()));
        catalog.insert("art".into(), Value::Array(items));
    }

    if let Some(arr) = obj.get("cels").and_then(Value::as_array) {
        let items: Vec<Value> = arr
            .iter()
            .filter_map(|v| {
                let m = v.as_object()?;
                let id = m.get("id")?.as_str()?;
                let frames = m
                    .get("frames")
                    .and_then(Value::as_array)
                    .map_or(0, Vec::len);
                let fps = m.get("fps").and_then(Value::as_u64).unwrap_or(12);
                let looping = m.get("loop").and_then(Value::as_bool).unwrap_or(false);
                Some(json!({"id": id, "frames": frames, "fps": fps, "loop": looping}))
            })
            .collect();
        counts.insert("cels".into(), json!(items.len()));
        catalog.insert("cels".into(), Value::Array(items));
    }

    if let Some(arr) = obj.get("components").and_then(Value::as_array) {
        let items: Vec<Value> = arr
            .iter()
            .filter_map(|v| {
                let m = v.as_object()?;
                let id = m.get("id")?.as_str()?;
                let parts: Vec<Value> = m
                    .get("layers")
                    .and_then(Value::as_array)
                    .map(|layers| {
                        layers
                            .iter()
                            .filter_map(|l| l.as_object()?.get("id")?.as_str().map(|s| json!(s)))
                            .collect()
                    })
                    .unwrap_or_default();
                Some(json!({"id": id, "parts": parts}))
            })
            .collect();
        counts.insert("components".into(), json!(items.len()));
        catalog.insert("components".into(), Value::Array(items));
    }

    for &section in ARRAY_SECTIONS {
        if matches!(section, "art" | "cels" | "components") {
            continue;
        }
        if let Some(arr) = obj.get(section).and_then(Value::as_array) {
            let ids: Vec<Value> = arr
                .iter()
                .filter_map(|v| v.as_object()?.get("id")?.as_str().map(|s| json!(s)))
                .collect();
            if !ids.is_empty() {
                counts.insert(section.into(), json!(ids.len()));
                catalog.insert(section.into(), Value::Array(ids));
            }
        }
    }

    for &section in MAP_SECTIONS {
        if let Some(map) = obj.get(section).and_then(Value::as_object)
            && !map.is_empty()
        {
            let ids: Vec<Value> = map.keys().map(|k| json!(k)).collect();
            counts.insert(section.into(), json!(ids.len()));
            catalog.insert(section.into(), Value::Array(ids));
        }
    }

    Ok(json!({
        "name": name,
        "description": description,
        "counts": counts,
        "catalog": catalog,
    }))
}
