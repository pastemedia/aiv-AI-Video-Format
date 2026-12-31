//! Hash-guarded semantic patch engine for both compiled `.aiv` containers and storyboard JSON.
//!
//! Replaces full-file regeneration during AI-native iterative directing with exact,
//! deterministic, SHA-256-guarded edits and human/machine-readable diffs.
use super::Project;
use aiv_container::hash;
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SemanticPatch {
    pub version: u8,
    pub base_source_sha256: String,
    pub ops: Vec<PatchOp>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum PatchOp {
    SetObject {
        scene: String,
        object: String,
        property: String,
        value: Value,
    },
    RemoveObjectProperty {
        scene: String,
        object: String,
        property: String,
    },
    SetScene {
        scene: String,
        property: String,
        value: Value,
    },
    AddTrack {
        scene: String,
        object: String,
        property: String,
        from: Value,
        to: Value,
        start: String,
        end: String,
        #[serde(default)]
        ease: Option<String>,
    },
    ClearTracks {
        scene: String,
        object: String,
        #[serde(default)]
        property: Option<String>,
    },
    SetMovie {
        property: String,
        value: Value,
    },
}

#[derive(Clone, Debug, Serialize)]
pub struct PatchOutcome {
    pub base_source_sha256: String,
    pub new_source_sha256: String,
    pub ops_applied: usize,
    pub changed_lines: usize,
    pub diff: String,
}

fn format_shadow_value(v: &Value) -> Result<String> {
    match v {
        Value::String(s) => Ok(s.trim().to_owned()),
        Value::Object(map) => {
            let off = map
                .get("offset")
                .and_then(|x| x.as_array())
                .filter(|a| a.len() == 2)
                .context("Shadow.offset expects [dx,dy]")?;
            let dx = off[0].as_f64().context("Shadow.offset[0] number")?;
            let dy = off[1].as_f64().context("Shadow.offset[1] number")?;
            let blur = map
                .get("blur")
                .and_then(|x| x.as_f64())
                .context("Shadow.blur number")?;
            let color = map
                .get("color")
                .and_then(|x| x.as_str())
                .context("Shadow.color #RRGGBB")?;
            let opacity = map
                .get("opacity")
                .and_then(|x| x.as_f64())
                .context("Shadow.opacity number")?;
            Ok(format!("{dx},{dy} {blur} {color} {opacity}"))
        }
        _ => {
            bail!("Shadow expects \"dx,dy blur #RRGGBB opacity\" or {{offset,blur,color,opacity}}")
        }
    }
}

fn format_prop_value(prop: &str, v: &Value) -> Result<String> {
    match prop {
        "Fx" | "Grade" | "Typography" | "Clip" | "Camera3D" => Ok(serde_json::to_string(v)?),
        "Shadow" => format_shadow_value(v),
        "Text" | "Title" => match v {
            Value::String(s) => Ok(serde_json::to_string(s)?),
            _ => bail!("property '{prop}' expects a JSON string"),
        },
        "Center" | "Pivot" | "Size" => match v {
            Value::Array(arr) if arr.len() == 2 => {
                let a = arr[0].as_f64().context("expected numeric coordinate")?;
                let b = arr[1].as_f64().context("expected numeric coordinate")?;
                Ok(format!("{a},{b}"))
            }
            Value::String(s) => Ok(s.clone()),
            _ => bail!("property '{prop}' expects [x,y] or \"x,y\""),
        },
        "Radius" | "FontSize" => match v {
            Value::Number(n) => Ok(format!("{n}px")),
            Value::String(s) => Ok(s.clone()),
            _ => bail!("property '{prop}' expects a number or \"Npx\""),
        },
        _ => match v {
            Value::String(s) => Ok(s.clone()),
            Value::Number(n) => Ok(n.to_string()),
            Value::Bool(b) => Ok(b.to_string()),
            _ => Ok(serde_json::to_string(v)?),
        },
    }
}

fn canonical_object_prop(name: &str, value: Option<&Value>) -> Result<&'static str> {
    match name.trim().to_ascii_lowercase().as_str() {
        "color" => Ok("Color"),
        "gradient" => Ok("Gradient"),
        "center" => Ok("Center"),
        "pivot" => Ok("Pivot"),
        "size" => Ok("Size"),
        "radius" => Ok("Radius"),
        "layer" => Ok("Layer"),
        "form" => Ok("Form"),
        "text" => Ok("Text"),
        "fontsize" | "font_size" => Ok("FontSize"),
        "fontfamily" | "font_family" => Ok("Font"),
        "font" => match value {
            Some(Value::String(s))
                if !s.trim_end().ends_with("px") && s.trim().parse::<f64>().is_err() =>
            {
                Ok("Font")
            }
            _ => Ok("FontSize"),
        },
        "rotation" => Ok("Rotation"),
        "scale" => Ok("Scale"),
        "scalex" | "scale_x" => Ok("ScaleX"),
        "scaley" | "scale_y" => Ok("ScaleY"),
        "shearx" | "shear_x" => Ok("ShearX"),
        "sheary" | "shear_y" => Ok("ShearY"),
        "opacity" => Ok("Opacity"),
        "blur" => Ok("Blur"),
        "z" | "z3d" => Ok("Z"),
        "rotx" | "rot_x" => Ok("RotX"),
        "roty" | "rot_y" => Ok("RotY"),
        "blend" => Ok("Blend"),
        "step" | "stepframes" | "step_frames" => Ok("Step"),
        "composite" => Ok("Composite"),
        "fx" => Ok("Fx"),
        "shadow" => Ok("Shadow"),
        "mask" => Ok("Mask"),
        "clip" => Ok("Clip"),
        "typography" => Ok("Typography"),
        "span" => Ok("Span"),
        "parent" => Ok("Parent"),
        "asset" => Ok("Asset"),
        other => bail!("unsupported object property '{other}'"),
    }
}

fn canonical_scene_prop(name: &str) -> Result<&'static str> {
    match name.trim().to_ascii_lowercase().as_str() {
        "background" => Ok("Background"),
        "grade" => Ok("Grade"),
        "transition" => Ok("Transition"),
        "camera3d" | "camera_3d" => Ok("Camera3D"),
        other => bail!("unsupported scene property '{other}'"),
    }
}

fn canonical_track_cmd(name: &str) -> Result<&'static str> {
    match name.trim().to_ascii_lowercase().as_str() {
        "move" | "center" => Ok("Move"),
        "rotate" | "rotation" => Ok("Rotate"),
        "scale" => Ok("Scale"),
        "scalex" | "scale_x" => Ok("ScaleX"),
        "scaley" | "scale_y" => Ok("ScaleY"),
        "shearx" | "shear_x" => Ok("ShearX"),
        "sheary" | "shear_y" => Ok("ShearY"),
        "opacity" => Ok("Opacity"),
        "blur" => Ok("Blur"),
        "z" | "z3d" => Ok("Z"),
        "rotx" | "rot_x" => Ok("RotX"),
        "roty" | "rot_y" => Ok("RotY"),
        other => bail!("unsupported track property '{other}'"),
    }
}

fn strip_line_comment(line: &str) -> &str {
    let bytes = line.as_bytes();
    let mut in_str = false;
    let mut esc = false;
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if in_str {
            if esc {
                esc = false;
            } else if b == b'\\' {
                esc = true;
            } else if b == b'"' {
                in_str = false;
            }
        } else if b == b'"' {
            in_str = true;
        } else if b == b'/' && bytes.get(i + 1) == Some(&b'/') {
            return line[..i].trim();
        }
        i += 1;
    }
    line.trim()
}

fn prop_key_matches(line: &str, key: &str) -> bool {
    let clean = strip_line_comment(line);
    clean
        .split_once(':')
        .is_some_and(|(k, _)| k.trim().eq_ignore_ascii_case(key))
}

fn find_scene_span(lines: &[String], scene_id: &str) -> Result<(usize, usize)> {
    let mut start = None;
    let mut depth = 0usize;
    for (idx, line) in lines.iter().enumerate() {
        let t = strip_line_comment(line);
        if t.is_empty() {
            continue;
        }
        let mut parts = t.split_whitespace();
        let head = parts.next().unwrap_or("");
        if let Some(s0) = start {
            if head.eq_ignore_ascii_case("Object") {
                depth += 1;
            } else if head.eq_ignore_ascii_case("End") && parts.next().is_none() {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Ok((s0, idx));
                }
            }
        } else if head.eq_ignore_ascii_case("Scene") && parts.next() == Some(scene_id) {
            start = Some(idx);
            depth = 1;
        }
    }
    bail!("unknown scene '{scene_id}'")
}

fn find_object_span(
    lines: &[String],
    scene_start: usize,
    scene_end: usize,
    obj_id: &str,
) -> Result<(usize, usize)> {
    let mut i = scene_start + 1;
    while i < scene_end {
        let t = strip_line_comment(&lines[i]);
        let mut parts = t.split_whitespace();
        let head = parts.next().unwrap_or("");
        if head.eq_ignore_ascii_case("Object") {
            let name = parts.next();
            let obj_start = i;
            i += 1;
            while i < scene_end {
                let ct = strip_line_comment(&lines[i]);
                if ct.eq_ignore_ascii_case("End") {
                    break;
                }
                i += 1;
            }
            if name == Some(obj_id) {
                return Ok((obj_start, i));
            }
        }
        i += 1;
    }
    bail!("unknown object '{obj_id}'")
}

fn apply_op(lines: &mut Vec<String>, op: &PatchOp) -> Result<()> {
    match op {
        PatchOp::SetMovie { property, value } => {
            let key = match property.trim().to_ascii_lowercase().as_str() {
                "title" => "Title",
                "fps" => "FPS",
                other => bail!("unsupported movie property '{other}' (use Title or FPS)"),
            };
            let formatted = format_prop_value(key, value)?;
            for line in lines.iter_mut() {
                if prop_key_matches(line, key) {
                    *line = format!("{key}: {formatted}");
                    return Ok(());
                }
            }
            bail!("movie header '{key}' not found");
        }
        PatchOp::SetScene {
            scene,
            property,
            value,
        } => {
            let key = canonical_scene_prop(property)?;
            let formatted = format_prop_value(key, value)?;
            let (s0, s1) = find_scene_span(lines, scene)?;
            let mut in_obj = false;
            let mut insert_at = s0 + 1;
            for (idx, line) in lines.iter_mut().enumerate().take(s1).skip(s0 + 1) {
                let t = strip_line_comment(line);
                if t.is_empty() {
                    continue;
                }
                let head = t.split_whitespace().next().unwrap_or("");
                if head.eq_ignore_ascii_case("Object") {
                    in_obj = true;
                } else if t.eq_ignore_ascii_case("End") {
                    in_obj = false;
                } else if !in_obj {
                    if prop_key_matches(line, key) {
                        *line = format!("  {key}: {formatted}");
                        return Ok(());
                    }
                    if prop_key_matches(line, "Background")
                        || prop_key_matches(line, "Grade")
                        || prop_key_matches(line, "Transition")
                        || prop_key_matches(line, "Camera3D")
                    {
                        insert_at = idx + 1;
                    }
                }
            }
            lines.insert(insert_at, format!("  {key}: {formatted}"));
            Ok(())
        }
        PatchOp::SetObject {
            scene,
            object,
            property,
            value,
        } => {
            let key = canonical_object_prop(property, Some(value))?;
            let formatted = format_prop_value(key, value)?;
            let (s0, s1) = find_scene_span(lines, scene)?;
            let (o0, o1) = find_object_span(lines, s0, s1, object)?;
            for line in lines.iter_mut().take(o1).skip(o0 + 1) {
                if prop_key_matches(line, key) {
                    *line = format!("    {key}: {formatted}");
                    return Ok(());
                }
            }
            lines.insert(o1, format!("    {key}: {formatted}"));
            Ok(())
        }
        PatchOp::RemoveObjectProperty {
            scene,
            object,
            property,
        } => {
            let key = canonical_object_prop(property, None)?;
            let (s0, s1) = find_scene_span(lines, scene)?;
            let (o0, o1) = find_object_span(lines, s0, s1, object)?;
            let pos = ((o0 + 1)..o1)
                .find(|&idx| prop_key_matches(&lines[idx], key))
                .with_context(|| format!("property '{key}' not present on {scene}.{object}"))?;
            lines.remove(pos);
            Ok(())
        }
        PatchOp::AddTrack {
            scene,
            object,
            property,
            from,
            to,
            start,
            end,
            ease,
        } => {
            let cmd = canonical_track_cmd(property)?;
            let (s0, s1) = find_scene_span(lines, scene)?;
            let _ = find_object_span(lines, s0, s1, object)?;
            let val_prop = if cmd == "Move" { "Center" } else { cmd };
            let f_str = format_prop_value(val_prop, from)?;
            let t_str = format_prop_value(val_prop, to)?;
            let ease_str = ease.as_deref().unwrap_or("smooth");
            let track_line = format!(
                "  {cmd} {object} from {f_str} to {t_str} from {start} to {end} ease {ease_str}"
            );
            lines.insert(s1, track_line);
            Ok(())
        }
        PatchOp::ClearTracks {
            scene,
            object,
            property,
        } => {
            let filter_cmd = property.as_deref().map(canonical_track_cmd).transpose()?;
            let (s0, s1) = find_scene_span(lines, scene)?;
            let mut in_obj = false;
            let mut idx = s0 + 1;
            let mut end = s1;
            while idx < end {
                let t = strip_line_comment(&lines[idx]);
                if t.is_empty() {
                    idx += 1;
                    continue;
                }
                let mut parts = t.split_whitespace();
                let head = parts.next().unwrap_or("");
                if head.eq_ignore_ascii_case("Object") {
                    in_obj = true;
                    idx += 1;
                    continue;
                }
                if t.eq_ignore_ascii_case("End") {
                    in_obj = false;
                    idx += 1;
                    continue;
                }
                if !in_obj {
                    let target = parts.next().unwrap_or("");
                    let low = head.to_ascii_lowercase();
                    let canon = match low.as_str() {
                        "move" => Some("Move"),
                        "rotate" => Some("Rotate"),
                        "scale" => Some("Scale"),
                        "scalex" => Some("ScaleX"),
                        "scaley" => Some("ScaleY"),
                        "shearx" => Some("ShearX"),
                        "sheary" => Some("ShearY"),
                        "opacity" => Some("Opacity"),
                        "blur" => Some("Blur"),
                        "z" => Some("Z"),
                        "rotx" => Some("RotX"),
                        "roty" => Some("RotY"),
                        _ => None,
                    };
                    if let Some(cmd) = canon
                        && target == object
                        && filter_cmd.is_none_or(|wanted| wanted == cmd)
                    {
                        lines.remove(idx);
                        end -= 1;
                        continue;
                    }
                }
                idx += 1;
            }
            Ok(())
        }
    }
}

fn compact_diff(old_src: &str, new_src: &str) -> (usize, String) {
    let old_lines: Vec<&str> = old_src.lines().collect();
    let new_lines: Vec<&str> = new_src.lines().collect();
    let max_len = old_lines.len().max(new_lines.len());
    let mut changed = 0usize;
    let mut out = String::new();
    for i in 0..max_len {
        let a = old_lines.get(i).copied();
        let b = new_lines.get(i).copied();
        if a != b {
            changed += 1;
            if let Some(la) = a {
                out.push_str(&format!("-L{}: {la}\n", i + 1));
            }
            if let Some(lb) = b {
                out.push_str(&format!("+L{}: {lb}\n", i + 1));
            }
        }
    }
    (changed, out)
}

/// Apply a SHA-256-guarded `SemanticPatch` to a loaded `Project` and re-validate deterministically.
pub fn apply(mut p: Project, patch: &SemanticPatch) -> Result<(Project, PatchOutcome)> {
    ensure!(patch.version == 1, "unsupported semantic patch version");
    ensure!(
        !patch.ops.is_empty() && patch.ops.len() <= 128,
        "patch must contain 1..=128 ops"
    );
    let current_hash = hash(p.source.as_bytes());
    ensure!(
        current_hash == patch.base_source_sha256,
        "stale patch: expected source sha256 {current_hash}, got {}",
        patch.base_source_sha256
    );
    let mut lines: Vec<String> = p.source.lines().map(str::to_owned).collect();
    for (idx, op) in patch.ops.iter().enumerate() {
        apply_op(&mut lines, op).with_context(|| format!("patch.ops[{idx}]"))?;
    }
    let mut new_source = lines.join("\n");
    if p.source.ends_with('\n') {
        new_source.push('\n');
    }
    let movie = aiv_language::parse(&new_source).context("patched source validation failed")?;
    // Rebuild the exact referenced asset pool (including any newly required built-in @ fonts
    // and pruning unreferenced assets) so MANF stays 100% consistent with open().
    let assets = super::load_assets(&movie, |alias, _| {
        p.assets
            .get(alias)
            .cloned()
            .with_context(|| format!("patched source references missing asset '{alias}'"))
    })?;

    let (changed_lines, diff) = compact_diff(&p.source, &new_source);
    let new_hash = hash(new_source.as_bytes());
    p.source = new_source;
    p.movie = movie;
    p.assets = assets;
    Ok((
        p,
        PatchOutcome {
            base_source_sha256: current_hash,
            new_source_sha256: new_hash,
            ops_applied: patch.ops.len(),
            changed_lines,
            diff,
        },
    ))
}

/// RFC 6902 JSON Patch op for editing storyboard `.json` files safely.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct JsonPatchOp {
    pub op: String,
    pub path: String,
    #[serde(default)]
    pub value: Option<Value>,
}

fn unescape_pointer(seg: &str) -> String {
    seg.replace("~1", "/").replace("~0", "~")
}

/// Apply hash-guarded RFC 6902 JSON Patch (`add`, `replace`, `remove`) to a storyboard JSON string.
pub fn patch_storyboard(
    raw_json: &str,
    base_sha256: &str,
    ops: &[JsonPatchOp],
) -> Result<(String, String)> {
    let actual = hash(raw_json.as_bytes());
    ensure!(
        actual == base_sha256,
        "stale storyboard patch: expected sha256 {actual}, got {base_sha256}"
    );
    ensure!(!ops.is_empty() && ops.len() <= 128, "expected 1..=128 ops");
    let mut doc: Value = serde_json::from_str(raw_json).context("invalid storyboard JSON")?;
    for (idx, op) in ops.iter().enumerate() {
        ensure!(
            op.path.starts_with('/'),
            "ops[{idx}].path must be a JSON Pointer starting with '/'"
        );
        let segs: Vec<String> = op.path[1..].split('/').map(unescape_pointer).collect();
        let (last, parents) = segs.split_last().context("empty JSON pointer")?;
        let mut cur = &mut doc;
        for seg in parents {
            cur = match cur {
                Value::Object(map) => map
                    .get_mut(seg)
                    .with_context(|| format!("ops[{idx}] missing object key '{seg}'"))?,
                Value::Array(arr) => {
                    let i: usize = seg
                        .parse()
                        .with_context(|| format!("ops[{idx}] invalid array index '{seg}'"))?;
                    arr.get_mut(i)
                        .with_context(|| format!("ops[{idx}] array index {i} out of range"))?
                }
                _ => bail!("ops[{idx}] cannot traverse non-container at '{seg}'"),
            };
        }
        match op.op.as_str() {
            "add" => {
                let val = op.value.clone().context("add requires value")?;
                match cur {
                    Value::Object(map) => {
                        map.insert(last.clone(), val);
                    }
                    Value::Array(arr) => {
                        if last == "-" {
                            arr.push(val);
                        } else {
                            let i: usize = last.parse().context("invalid array index")?;
                            ensure!(i <= arr.len(), "array index out of range");
                            arr.insert(i, val);
                        }
                    }
                    _ => bail!("ops[{idx}] add target is not object/array"),
                }
            }
            "replace" => {
                let val = op.value.clone().context("replace requires value")?;
                match cur {
                    Value::Object(map) => {
                        ensure!(
                            map.contains_key(last),
                            "ops[{idx}] replace key '{last}' not found"
                        );
                        map.insert(last.clone(), val);
                    }
                    Value::Array(arr) => {
                        let i: usize = last.parse().context("invalid array index")?;
                        ensure!(i < arr.len(), "ops[{idx}] array index out of range");
                        arr[i] = val;
                    }
                    _ => bail!("ops[{idx}] replace target is not object/array"),
                }
            }
            "remove" => match cur {
                Value::Object(map) => {
                    ensure!(
                        map.remove(last).is_some(),
                        "ops[{idx}] remove key '{last}' not found"
                    );
                }
                Value::Array(arr) => {
                    let i: usize = last.parse().context("invalid array index")?;
                    ensure!(i < arr.len(), "ops[{idx}] array index out of range");
                    arr.remove(i);
                }
                _ => bail!("ops[{idx}] remove target is not object/array"),
            },
            other => {
                bail!("ops[{idx}] unsupported JSON Patch op '{other}' (use add/replace/remove)")
            }
        }
    }
    let out = serde_json::to_string_pretty(&doc)?;
    let new_hash = hash(out.as_bytes());
    Ok((out, new_hash))
}
