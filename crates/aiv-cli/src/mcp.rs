//! Built-in Model Context Protocol (MCP) JSON-RPC 2.0 stdio server (`aiv mcp`).
//!
//! Enables any MCP-compatible AI client (Claude Desktop, Claude Code, Gemini CLI,
//! Cursor, ChatGPT MCP connectors, or custom agents) to author, inspect, visually
//! review via contact sheets, lint, semantically patch, and export Omega AIV movies
//! in a closed loop while keeping output `.aiv` containers 100% inert and offline.
use aiv_compiler::{bounded, lint, open, patch, story};
use aiv_container::{MIB, hash, save};
use aiv_render_cpu::{render, sheet};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, Write},
    path::{Component, Path, PathBuf},
};

fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = if chunk.len() > 1 {
            u32::from(chunk[1])
        } else {
            0
        };
        let b2 = if chunk.len() > 2 {
            u32::from(chunk[2])
        } else {
            0
        };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((n >> 6) & 63) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(n & 63) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

fn resolve_path(root: &Path, raw: &str) -> Result<PathBuf> {
    let p = Path::new(raw);
    ensure!(!raw.trim().is_empty(), "path must not be empty");
    let joined = if p.is_absolute() {
        p.to_path_buf()
    } else {
        root.join(p)
    };
    let mut clean = PathBuf::new();
    for comp in joined.components() {
        match comp {
            Component::Prefix(pre) => clean.push(pre.as_os_str()),
            Component::RootDir => clean.push(comp.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => {
                ensure!(clean.pop(), "path escapes root");
            }
            Component::Normal(seg) => clean.push(seg),
        }
    }
    ensure!(
        clean.starts_with(root),
        "path '{}' is outside MCP root '{}'",
        raw,
        root.display()
    );
    // Resolve symlinks on the target or its deepest existing ancestor to prevent symlink escapes.
    let mut ancestor = clean.as_path();
    let mut tail = Vec::new();
    while !ancestor.exists() {
        let Some(name) = ancestor.file_name() else {
            break;
        };
        tail.push(name.to_os_string());
        let Some(parent) = ancestor.parent() else {
            break;
        };
        ancestor = parent;
    }
    if ancestor.exists() {
        let mut real = ancestor.canonicalize()?;
        for seg in tail.into_iter().rev() {
            real.push(seg);
        }
        ensure!(
            real.starts_with(root),
            "path '{}' resolves outside MCP root '{}' via symlink",
            raw,
            root.display()
        );
        return Ok(real);
    }
    Ok(clean)
}

fn write_file_checked(path: &Path, bytes: &[u8], overwrite: bool) -> Result<()> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }
    if overwrite && path.exists() {
        let dir = path.parent().unwrap_or_else(|| Path::new("."));
        let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
        tmp.write_all(bytes)?;
        tmp.as_file().sync_all()?;
        tmp.persist(path).map_err(|e| e.error)?;
        Ok(())
    } else {
        save(path, bytes, false)
    }
}

fn parse_size(s: &str) -> Result<[u32; 2]> {
    let (a, b) = s.split_once('x').context("expected WxH")?;
    Ok([a.parse()?, b.parse()?])
}

fn parse_hex_rgb(s: &str) -> Result<[u8; 3]> {
    let hex = s.trim().trim_start_matches('#');
    ensure!(
        hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()),
        "expected #RRGGBB"
    );
    let v = u32::from_str_radix(hex, 16)?;
    Ok([(v >> 16) as u8, (v >> 8) as u8, v as u8])
}

fn parse_fps_rat(s: &str) -> Result<[u32; 2]> {
    if let Some((a, b)) = s.split_once('/') {
        Ok([a.parse()?, b.parse()?])
    } else {
        Ok([s.parse()?, 1])
    }
}

fn tools_schema() -> Value {
    json!([
        {
            "name": "aiv_get_guide",
            "description": "Get focused Omega AIV authoring instructions, storyboard JSON Schema, and/or the movie-grade cinema_harbor reference example.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "mode": {"type": "string", "enum": ["cinema", "directions", "full"], "default": "cinema"},
                    "include_schema": {"type": "boolean", "default": false},
                    "include_example": {"type": "boolean", "default": false}
                }
            }
        },
        {
            "name": "aiv_compile_story",
            "description": "Compile a storyboard JSON (or Cast/directions script) into an editable, inert .aiv file, optionally merging reusable Show Bible libraries, embedding a POST poster and PROV provenance metadata, and immediately running the spatial/audio linter.",
            "inputSchema": {
                "type": "object",
                "required": ["storyboard", "out"],
                "properties": {
                    "storyboard": {"description": "Storyboard JSON object, JSON string, or Cast/directions text."},
                    "out": {"type": "string", "description": "Output .aiv path inside workspace root."},
                    "assets_dir": {"type": "string", "description": "Optional directory for local PNG/SVG/WAV/AIVCEL aliases and Show Bible libraries."},
                    "libraries": {"type": "array", "items": {"type": "string"}, "description": "Optional list of Show Bible JSON library paths inside workspace root to merge before compiling."},
                    "poster": {"type": "boolean", "default": true},
                    "provenance": {"type": "object", "description": "Optional PROV metadata object (e.g. model, generator, prompt_summary)."},
                    "overwrite": {"type": "boolean", "default": true}
                }
            }
        },
        {
            "name": "aiv_validate",
            "description": "Strictly validate an .aiv file, verifying container hashes, deterministic recompilation, and embedded media.",
            "inputSchema": {
                "type": "object",
                "required": ["file"],
                "properties": {
                    "file": {"type": "string"},
                    "strict": {"type": "boolean", "default": true}
                }
            }
        },
        {
            "name": "aiv_lint",
            "description": "Run the deterministic spatial, rig-connectivity, text safe-margin, and audio linter on an .aiv file. Catches floating rig joints, clipped titles, offscreen objects, and audio clipping.",
            "inputSchema": {
                "type": "object",
                "required": ["file"],
                "properties": {
                    "file": {"type": "string"}
                }
            }
        },
        {
            "name": "aiv_inspect_frame",
            "description": "Return exact computed world-space bounding boxes, pivot coordinates, depths, opacities, and audio loudness at timestamp `at` (seconds).",
            "inputSchema": {
                "type": "object",
                "required": ["file", "at"],
                "properties": {
                    "file": {"type": "string"},
                    "at": {"type": "number", "minimum": 0}
                }
            }
        },
        {
            "name": "aiv_render_frame",
            "description": "Render a single frame PNG of an .aiv file at timestamp `at` (seconds) and return it directly as an image for visual inspection.",
            "inputSchema": {
                "type": "object",
                "required": ["file", "at"],
                "properties": {
                    "file": {"type": "string"},
                    "at": {"type": "number", "minimum": 0},
                    "size": {"type": "string", "description": "Optional WxH override, e.g. 640x360."},
                    "out": {"type": "string", "description": "Optional output PNG path to save on disk."},
                    "overwrite": {"type": "boolean", "default": true}
                }
            }
        },
        {
            "name": "aiv_render_contact_sheet",
            "description": "Render an N-panel timestamped contact sheet PNG across the entire movie (with optional bounding-box/pivot/safe-area debug overlay) and return it directly as an image for visual critique.",
            "inputSchema": {
                "type": "object",
                "required": ["file"],
                "properties": {
                    "file": {"type": "string"},
                    "samples": {"type": "integer", "minimum": 1, "maximum": 16, "default": 6},
                    "cols": {"type": "integer", "minimum": 1, "maximum": 6, "default": 3},
                    "tile_size": {"type": "string", "default": "426x240"},
                    "overlay": {"type": "boolean", "default": false},
                    "times": {"type": "array", "items": {"type": "number"}},
                    "out": {"type": "string", "description": "Optional output PNG path to save on disk."},
                    "overwrite": {"type": "boolean", "default": true}
                }
            }
        },
        {
            "name": "aiv_patch",
            "description": "Apply hash-guarded semantic patches to an .aiv movie (set_object, set_scene, add_track, clear_tracks, set_movie) or RFC 6902 JSON Patch to a storyboard .json file without regenerating the entire document.",
            "inputSchema": {
                "type": "object",
                "required": ["file", "base_sha256", "ops"],
                "properties": {
                    "file": {"type": "string"},
                    "base_sha256": {"type": "string", "description": "Expected SHA-256 of existing .aiv SRC0 source or storyboard JSON."},
                    "ops": {"type": "array", "items": {"type": "object"}},
                    "out": {"type": "string", "description": "Optional output path (defaults to updating `file` when overwrite=true)."},
                    "dry_run": {"type": "boolean", "default": false},
                    "overwrite": {"type": "boolean", "default": true}
                }
            }
        },
        {
            "name": "aiv_pack_cel",
            "description": "Pack transparent PNG/SVG frames OR slice a grid sprite-sheet PNG (with optional chroma-key matting) into a lossless RGBA .aivcel flipbook.",
            "inputSchema": {
                "type": "object",
                "required": ["out"],
                "properties": {
                    "frames": {"type": "array", "items": {"type": "string"}},
                    "sheet": {"type": "string", "description": "Path to a grid sprite-sheet PNG."},
                    "grid": {"type": "string", "description": "COLSxROWS grid dimensions when using `sheet`, e.g. 4x2."},
                    "chroma_key": {"type": "string", "description": "Optional #RRGGBB background color to key out."},
                    "tolerance": {"type": "integer", "minimum": 1, "maximum": 255, "default": 45},
                    "fps": {"type": "string", "default": "12"},
                    "size": {"type": "string"},
                    "loop": {"type": "boolean", "default": true},
                    "out": {"type": "string"},
                    "overwrite": {"type": "boolean", "default": true}
                }
            }
        },
        {
            "name": "aiv_export",
            "description": "Export an .aiv movie to H.264/AAC .mp4, 48kHz PCM .wav, Final Cut/Resolve/Premiere .fcpxml, or OpenTimelineIO .otio.",
            "inputSchema": {
                "type": "object",
                "required": ["file", "out"],
                "properties": {
                    "file": {"type": "string"},
                    "out": {"type": "string"},
                    "size": {"type": "string"},
                    "timeline_only": {"type": "boolean", "default": false, "description": "For .fcpxml/.otio: omit rendering MP4/WAV media stems."}
                }
            }
        },
        {
            "name": "aiv_ingest_voice",
            "description": "Normalize external TTS audio (WAV/MP3/M4A/OGG/FLAC) into 48kHz PCM16 WAV, parse optional .srt/.vtt/Whisper JSON captions into storyboard layers, and stamp PROV provenance.",
            "inputSchema": {
                "type": "object",
                "required": ["file", "alias", "out_dir"],
                "properties": {
                    "file": {"type": "string"},
                    "alias": {"type": "string"},
                    "out_dir": {"type": "string"},
                    "captions": {"type": "string"},
                    "speaker": {"type": "string"},
                    "size": {"type": "string", "default": "1280x720"},
                    "generator": {"type": "string"},
                    "model": {"type": "string"},
                    "prompt": {"type": "string"}
                }
            }
        },
        {
            "name": "aiv_ingest_sheet",
            "description": "Convert and slice an AI-generated sprite sheet (PNG/JPG/WebP) with optional automatic corner chroma-key matting into a lossless RGBA .aivcel flipbook + PROV provenance.",
            "inputSchema": {
                "type": "object",
                "required": ["file", "alias", "grid", "out_dir"],
                "properties": {
                    "file": {"type": "string"},
                    "alias": {"type": "string"},
                    "grid": {"type": "string", "description": "COLSxROWS grid, e.g. 4x2."},
                    "out_dir": {"type": "string"},
                    "auto_key": {"type": "boolean", "default": true},
                    "chroma_key": {"type": "string"},
                    "tolerance": {"type": "integer", "default": 45},
                    "fps": {"type": "string", "default": "12"},
                    "loop": {"type": "boolean", "default": true},
                    "frames": {"type": "integer"},
                    "generator": {"type": "string"},
                    "model": {"type": "string"},
                    "prompt": {"type": "string"}
                }
            }
        },
        {
            "name": "aiv_extract_library",
            "description": "Extract a reusable Show Bible JSON library (art, cels, multi-part components, rigs, environments, looks, presets) from any existing .aiv movie or storyboard .json so characters, props, and scenes can be reused across episodes.",
            "inputSchema": {
                "type": "object",
                "required": ["file", "out"],
                "properties": {
                    "file": {"type": "string", "description": "Input .aiv movie or storyboard .json path inside workspace root."},
                    "out": {"type": "string", "description": "Output Show Bible .json path inside workspace root."},
                    "name": {"type": "string", "description": "Optional Show Bible display name."},
                    "libraries": {"type": "array", "items": {"type": "string"}, "description": "Optional extra library paths to merge when extracting from a storyboard .json."},
                    "assets_dir": {"type": "string", "description": "Optional directory for resolving referenced libraries when extracting from a storyboard .json."},
                    "overwrite": {"type": "boolean", "default": true}
                }
            }
        },
        {
            "name": "aiv_inspect_library",
            "description": "Inspect a Show Bible JSON library and return every reusable art alias, cel sequence, component (including exact overridable part IDs), rig, character, environment, look, and preset.",
            "inputSchema": {
                "type": "object",
                "required": ["file"],
                "properties": {
                    "file": {"type": "string", "description": "Show Bible or storyboard .json path inside workspace root."}
                }
            }
        },
        {
            "name": "aiv_get_director_notes",
            "description": "Read human Point-at-Frame Director Notes pinned on a movie in aiv-studio (<stem>.notes.json), including exact scene_id, time_sec, clicked world coordinates, hit object_id, bounds, and current movie source_sha256.",
            "inputSchema": {
                "type": "object",
                "required": ["file"],
                "properties": {
                    "file": {"type": "string", "description": "Movie .aiv path (or .notes.json sidecar path) inside workspace root."},
                    "status": {"type": "string", "enum": ["open", "resolved", "all"], "default": "open"}
                }
            }
        },
        {
            "name": "aiv_resolve_note",
            "description": "Mark a human Director Note as resolved (or reopen it) with an explanation after applying fixes, updating the live sidecar so aiv-studio reflects the change immediately.",
            "inputSchema": {
                "type": "object",
                "required": ["file", "note_id"],
                "properties": {
                    "file": {"type": "string", "description": "Movie .aiv path (or .notes.json sidecar path) inside workspace root."},
                    "note_id": {"type": "string", "description": "Director note ID, e.g. note-1."},
                    "resolution": {"type": "string", "description": "Short summary of how the note was addressed."},
                    "reopen": {"type": "boolean", "default": false}
                }
            }
        },
        {
            "name": "aiv_gen_sfx",
            "description": "Synthesize a deterministic 48kHz stereo anime SFX WAV offline (sword-slash, metal-clash, whoosh, punch-impact, haki-boom, explosion, energy-charge, taiko-hit, ocean-waves, wind-gust, thunder, sparkle, riser, heartbeat).",
            "inputSchema": {
                "type": "object",
                "required": ["preset", "out"],
                "properties": {
                    "preset": {"type": "string"},
                    "duration": {"type": "number", "minimum": 0.1, "maximum": 12.0},
                    "pitch": {"type": "number", "minimum": 0.25, "maximum": 4.0, "default": 1.0},
                    "seed": {"type": "integer", "default": 1},
                    "out": {"type": "string"},
                    "overwrite": {"type": "boolean", "default": true}
                }
            }
        },
        {
            "name": "aiv_gen_music",
            "description": "Synthesize a BPM-locked multi-track anime background score WAV offline (pirate-adventure, anime-battle, emotional, mystery, victory).",
            "inputSchema": {
                "type": "object",
                "required": ["mood", "out"],
                "properties": {
                    "mood": {"type": "string", "enum": ["pirate-adventure", "anime-battle", "emotional", "mystery", "victory"]},
                    "bpm": {"type": "number", "minimum": 60, "maximum": 200, "default": 132},
                    "duration": {"type": "number", "minimum": 1, "maximum": 60, "default": 8},
                    "seed": {"type": "integer", "default": 1},
                    "out": {"type": "string"},
                    "overwrite": {"type": "boolean", "default": true}
                }
            }
        },
        {
            "name": "aiv_gen_tts",
            "description": "Generate an offline 48kHz stereo voice dialogue WAV + automatic anime mouth lip-sync viseme cues (closed|A|E|I|O|U) using local piper/espeak-ng or the built-in deterministic formant engine.",
            "inputSchema": {
                "type": "object",
                "required": ["text", "out"],
                "properties": {
                    "text": {"type": "string"},
                    "voice": {"type": "string", "default": "hero"},
                    "rate": {"type": "number", "minimum": 0.5, "maximum": 2.0, "default": 1.0},
                    "engine": {"type": "string", "enum": ["builtin", "auto", "piper", "espeak"], "default": "builtin"},
                    "out": {"type": "string"},
                    "overwrite": {"type": "boolean", "default": true}
                }
            }
        },
        {
            "name": "aiv_gen_mesh",
            "description": "Generate an inert cel/toon-shaded 3D .aivmesh asset from a built-in anime preset (pirate-ship, island, sword, treasure-chest, lantern, cube, sphere, cylinder, cone, torus) or convert a Wavefront .obj file.",
            "inputSchema": {
                "type": "object",
                "required": ["out"],
                "properties": {
                    "preset": {"type": "string"},
                    "obj": {"type": "string", "description": "Optional Wavefront .obj path inside workspace root."},
                    "color": {"type": "string", "description": "Optional primary base color (#RRGGBB)."},
                    "accent": {"type": "string", "description": "Optional accent color (#RRGGBB)."},
                    "outline": {"type": "number", "minimum": 0, "maximum": 16, "default": 2.2},
                    "out": {"type": "string"},
                    "overwrite": {"type": "boolean", "default": true}
                }
            }
        }
    ])
}

fn load_mcp_extra_libraries(root: &Path, args: &Value) -> Result<Vec<(String, String)>> {
    let Some(arr) = args.get("libraries").and_then(Value::as_array) else {
        return Ok(Vec::new());
    };
    let mut out = Vec::with_capacity(arr.len());
    for (i, item) in arr.iter().enumerate() {
        let raw_path = item
            .as_str()
            .with_context(|| format!("libraries[{i}] must be a string path"))?;
        let path = resolve_path(root, raw_path)?;
        let raw = bounded(&path, story::library::MAX_LIBRARY_BYTES)?;
        let text = String::from_utf8(raw)
            .with_context(|| format!("library '{}' must be UTF-8 JSON", path.display()))?;
        let label = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("library")
            .to_owned();
        out.push((label, text));
    }
    Ok(out)
}

fn load_mcp_named_library(root: &Path, name: &str, search_dirs: &[PathBuf]) -> Result<String> {
    let clean = story::library::validate_name(name)?;
    let candidates: Vec<String> = if clean.ends_with(".json") || clean.ends_with(".JSON") {
        vec![clean]
    } else {
        vec![format!("{clean}.json"), clean]
    };
    for dir in search_dirs {
        for cand in &candidates {
            let candidate = dir.join(cand);
            if candidate.is_file() {
                let real = candidate.canonicalize()?;
                ensure!(
                    real.starts_with(root),
                    "library '{name}' escapes MCP root '{}'",
                    root.display()
                );
                let raw = bounded(&real, story::library::MAX_LIBRARY_BYTES)?;
                return String::from_utf8(raw)
                    .with_context(|| format!("library '{name}' must be UTF-8 JSON"));
            }
        }
    }
    bail!(
        "library '{name}' not found inside workspace root '{}'",
        root.display()
    )
}

fn call_tool(root: &Path, name: &str, args: &Value) -> Result<Value> {
    match name {
        "aiv_get_guide" => {
            let mode = args.get("mode").and_then(Value::as_str).unwrap_or("cinema");
            let prompt = story::prompt_for(mode)?;
            let mut payload = json!({
                "mode": mode,
                "prompt": prompt,
            });
            if args
                .get("include_schema")
                .and_then(Value::as_bool)
                .unwrap_or(false)
            {
                payload["schema"] = serde_json::from_str(story::SCHEMA)?;
            }
            if args
                .get("include_example")
                .and_then(Value::as_bool)
                .unwrap_or(false)
            {
                payload["example"] = serde_json::from_str(story::CINEMA_SAMPLE)?;
            }
            Ok(json!({
                "content": [{"type": "text", "text": serde_json::to_string_pretty(&payload)?}]
            }))
        }
        "aiv_compile_story" => {
            let raw_story = match args.get("storyboard").context("missing storyboard")? {
                Value::String(s) => s.clone(),
                other => serde_json::to_string(other)?,
            };
            let out_path = resolve_path(
                root,
                args.get("out")
                    .and_then(Value::as_str)
                    .context("missing out")?,
            )?;
            let assets_dir = args
                .get("assets_dir")
                .and_then(Value::as_str)
                .map(|p| resolve_path(root, p))
                .transpose()?;
            let overwrite = args
                .get("overwrite")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let want_poster = args.get("poster").and_then(Value::as_bool).unwrap_or(true);
            let prov_bytes = args
                .get("provenance")
                .map(|v| -> Result<Vec<u8>> {
                    let raw = serde_json::to_vec(v)?;
                    aiv_compiler::validate_optional("PROV", &raw)?;
                    Ok(raw)
                })
                .transpose()?;

            let loaded_libs = load_mcp_extra_libraries(root, args)?;
            let extra_refs: Vec<(&str, &str)> = loaded_libs
                .iter()
                .map(|(k, v)| (k.as_str(), v.as_str()))
                .collect();
            let mut lib_dirs = Vec::new();
            if let Some(dir) = &assets_dir {
                lib_dirs.push(dir.clone());
            }
            if let Some(parent) = out_path.parent()
                && parent.starts_with(root)
            {
                lib_dirs.push(parent.to_path_buf());
            }
            lib_dirs.push(root.to_path_buf());

            let (project, _) = story::compile_with_libraries(
                &raw_story,
                &extra_refs,
                |alias| {
                    let dir = assets_dir
                        .as_deref()
                        .context("storyboard references external asset; pass assets_dir")?;
                    let alias = aiv_language::id(alias)?;
                    for ext in [
                        "aivcel", "aivmesh", "aivmj", "png", "jpg", "jpeg", "svg", "ttf", "otf",
                        "wav", "mp4", "mkv", "webm", "mov",
                    ] {
                        let candidate = dir.join(format!("{alias}.{ext}"));
                        if candidate.is_file() {
                            let real = candidate.canonicalize()?;
                            ensure!(
                                real.starts_with(root),
                                "asset '{alias}' resolves outside MCP root '{}'",
                                root.display()
                            );
                            return aiv_export::import::story_asset(bounded(&real, 64 * MIB)?);
                        }
                    }
                    bail!("asset alias '{alias}' not found in {}", dir.display())
                },
                |lib_name| load_mcp_named_library(root, lib_name, &lib_dirs),
            )?;

            let mut extras: Vec<(&str, Vec<u8>)> = Vec::new();
            if want_poster {
                let [w, h] = project.movie.size;
                let factor = (640. / f64::from(w)).min(360. / f64::from(h)).min(1.);
                let sz = [w, h].map(|n| ((f64::from(n) * factor).round() as u32).max(1));
                let mid = project.movie.frames() / 2;
                let png = render(&project.movie, &project.assets, project.movie.tick(mid), sz)?
                    .encode_png()?;
                aiv_compiler::validate_optional("POST", &png)?;
                extras.push(("POST", png));
            }
            if let Some(prov) = prov_bytes {
                extras.push(("PROV", prov));
            }
            let encoded = if extras.is_empty() {
                project.encode()?
            } else {
                project.encode_with_options(3, &extras)?
            };
            write_file_checked(&out_path, &encoded, overwrite)?;

            let checked = aiv_compiler::check(&out_path, false)?;
            let lint_report = lint::lint(&project);
            let summary = json!({
                "ok": true,
                "out": out_path.display().to_string(),
                "bytes": encoded.len(),
                "source_sha256": hash(project.source.as_bytes()),
                "compiler": checked.compiler,
                "scenes": checked.project.movie.scenes.len(),
                "frames": checked.project.movie.frames(),
                "duration_sec": lint_report.duration_sec,
                "required_features": checked.features,
                "lint": lint_report,
            });
            Ok(json!({
                "content": [{"type": "text", "text": serde_json::to_string_pretty(&summary)?}]
            }))
        }
        "aiv_validate" => {
            let file = resolve_path(
                root,
                args.get("file")
                    .and_then(Value::as_str)
                    .context("missing file")?,
            )?;
            let strict = args.get("strict").and_then(Value::as_bool).unwrap_or(true);
            let checked = aiv_compiler::check(&file, false)?;
            if strict {
                for (name, b) in &checked.project.assets {
                    if aiv_assets::footage::is_video(b) {
                        let (_, duration) = aiv_assets::footage::inspect(b)?;
                        for tick in (0..duration).step_by(1600) {
                            aiv_assets::footage::frame(b, tick)
                                .with_context(|| format!("Decode {name} at tick {tick}"))?;
                        }
                    } else if aiv_assets::cel::is_cel(b) {
                        let info = aiv_assets::cel::inspect(b)?;
                        for i in 0..info.frames as usize {
                            aiv_assets::cel::frame_by_index(b, i)
                                .with_context(|| format!("Decode cel {name} frame {i}"))?;
                        }
                    } else if aiv_assets::mesh::is_mesh(b) {
                        aiv_assets::mesh::decode(b)
                            .with_context(|| format!("Decode 3D mesh {name}"))?;
                    }
                }
            }
            let res = json!({
                "valid": true,
                "strict": strict,
                "source_sha256": hash(checked.project.source.as_bytes()),
                "compiler": checked.compiler,
                "scenes": checked.project.movie.scenes.len(),
                "frames": checked.project.movie.frames(),
                "assets": checked.project.assets.len(),
                "required_features": checked.features,
            });
            Ok(json!({
                "content": [{"type": "text", "text": serde_json::to_string_pretty(&res)?}]
            }))
        }
        "aiv_lint" => {
            let file = resolve_path(
                root,
                args.get("file")
                    .and_then(Value::as_str)
                    .context("missing file")?,
            )?;
            let p = open(&file)?;
            let report = lint::lint(&p);
            Ok(json!({
                "content": [{"type": "text", "text": serde_json::to_string_pretty(&report)?}]
            }))
        }
        "aiv_inspect_frame" => {
            let file = resolve_path(
                root,
                args.get("file")
                    .and_then(Value::as_str)
                    .context("missing file")?,
            )?;
            let at = args
                .get("at")
                .and_then(Value::as_f64)
                .context("missing numeric `at`")?;
            let p = open(&file)?;
            let layout = lint::inspect_frame(&p, at);
            Ok(json!({
                "content": [{"type": "text", "text": serde_json::to_string_pretty(&layout)?}]
            }))
        }
        "aiv_render_frame" => {
            let file = resolve_path(
                root,
                args.get("file")
                    .and_then(Value::as_str)
                    .context("missing file")?,
            )?;
            let at = args
                .get("at")
                .and_then(Value::as_f64)
                .context("missing numeric `at`")?;
            let p = open(&file)?;
            let sz = match args.get("size").and_then(Value::as_str) {
                Some(s) => parse_size(s)?,
                None => {
                    let [w, h] = p.movie.size;
                    let scale = (960.0 / f64::from(w)).min(540.0 / f64::from(h)).min(1.0);
                    [
                        ((f64::from(w) * scale).round() as u32).max(1),
                        ((f64::from(h) * scale).round() as u32).max(1),
                    ]
                }
            };
            let tick = (at.max(0.0) * 48_000.0).min(p.movie.duration.saturating_sub(1) as f64);
            let png = render(&p.movie, &p.assets, tick, sz)?.encode_png()?;
            let mut saved = None;
            if let Some(out) = args.get("out").and_then(Value::as_str) {
                let out_path = resolve_path(root, out)?;
                let overwrite = args
                    .get("overwrite")
                    .and_then(Value::as_bool)
                    .unwrap_or(true);
                write_file_checked(&out_path, &png, overwrite)?;
                saved = Some(out_path.display().to_string());
            }
            let meta = json!({
                "at_sec": at,
                "size": sz,
                "bytes": png.len(),
                "saved": saved,
            });
            Ok(json!({
                "content": [
                    {"type": "text", "text": serde_json::to_string_pretty(&meta)?},
                    {"type": "image", "data": base64_encode(&png), "mimeType": "image/png"}
                ]
            }))
        }
        "aiv_render_contact_sheet" => {
            let file = resolve_path(
                root,
                args.get("file")
                    .and_then(Value::as_str)
                    .context("missing file")?,
            )?;
            let p = open(&file)?;
            let samples = args.get("samples").and_then(Value::as_u64).unwrap_or(6) as usize;
            let cols = args.get("cols").and_then(Value::as_u64).unwrap_or(3) as usize;
            let tile_size = match args.get("tile_size").and_then(Value::as_str) {
                Some(s) => parse_size(s)?,
                None => [426, 240],
            };
            let overlay = args
                .get("overlay")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let times: Vec<f64> = args
                .get("times")
                .and_then(Value::as_array)
                .map(|arr| arr.iter().filter_map(Value::as_f64).collect())
                .unwrap_or_default();
            let cs = sheet::render_contact_sheet(
                &p.movie,
                &p.assets,
                &sheet::SheetOptions {
                    samples,
                    cols,
                    tile_size,
                    overlay,
                    times,
                },
            )?;
            let png = cs.pixmap.encode_png()?;
            let mut saved = None;
            if let Some(out) = args.get("out").and_then(Value::as_str) {
                let out_path = resolve_path(root, out)?;
                let overwrite = args
                    .get("overwrite")
                    .and_then(Value::as_bool)
                    .unwrap_or(true);
                write_file_checked(&out_path, &png, overwrite)?;
                saved = Some(out_path.display().to_string());
            }
            let panels: Vec<Value> = cs
                .panels
                .iter()
                .map(|pan| {
                    json!({
                        "panel": pan.index,
                        "time_sec": pan.time_sec,
                        "scene": pan.scene_id,
                        "rect": pan.rect,
                    })
                })
                .collect();
            let meta = json!({
                "size": [cs.pixmap.width(), cs.pixmap.height()],
                "overlay": overlay,
                "saved": saved,
                "panels": panels,
            });
            Ok(json!({
                "content": [
                    {"type": "text", "text": serde_json::to_string_pretty(&meta)?},
                    {"type": "image", "data": base64_encode(&png), "mimeType": "image/png"}
                ]
            }))
        }
        "aiv_patch" => {
            let file = resolve_path(
                root,
                args.get("file")
                    .and_then(Value::as_str)
                    .context("missing file")?,
            )?;
            let base = args
                .get("base_sha256")
                .and_then(Value::as_str)
                .context("missing base_sha256")?;
            let ops_val = args.get("ops").context("missing ops")?.clone();
            let dry_run = args
                .get("dry_run")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let overwrite = args
                .get("overwrite")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let out_path = match args.get("out").and_then(Value::as_str) {
                Some(o) => resolve_path(root, o)?,
                None => file.clone(),
            };

            if file.extension().and_then(|e| e.to_str()) == Some("json") {
                let raw = fs::read_to_string(&file)?;
                let ops: Vec<patch::JsonPatchOp> = serde_json::from_value(ops_val)?;
                let (patched, new_hash) = patch::patch_storyboard(&raw, base, &ops)?;
                if !dry_run {
                    write_file_checked(&out_path, patched.as_bytes(), overwrite)?;
                }
                let res = json!({
                    "ok": true,
                    "dry_run": dry_run,
                    "base_sha256": base,
                    "new_sha256": new_hash,
                    "out": out_path.display().to_string(),
                });
                return Ok(json!({
                    "content": [{"type": "text", "text": serde_json::to_string_pretty(&res)?}]
                }));
            }

            let ops: Vec<patch::PatchOp> = serde_json::from_value(ops_val)?;
            let sp = patch::SemanticPatch {
                version: 1,
                base_source_sha256: base.to_owned(),
                ops,
            };
            let loaded = open(&file)?;
            let notes_path = aiv_compiler::notes::sidecar_path(&file);
            if notes_path.exists() {
                let book = aiv_compiler::notes::load(&notes_path)?;
                book.check_patch_locks_in_movie(&loaded.movie, &sp)?;
            }
            let mut orig_extras = aiv_compiler::optional_chunks(&file)?;
            let (updated, outcome) = patch::apply(loaded, &sp)?;
            if !dry_run {
                let encoded = if orig_extras.is_empty() {
                    updated.encode()?
                } else {
                    if orig_extras.iter().any(|(k, _)| k == "POST") {
                        let [w, h] = updated.movie.size;
                        let factor = (640. / f64::from(w)).min(360. / f64::from(h)).min(1.);
                        let sz = [w, h].map(|n| ((f64::from(n) * factor).round() as u32).max(1));
                        let mid = updated.movie.frames() / 2;
                        let png =
                            render(&updated.movie, &updated.assets, updated.movie.tick(mid), sz)?
                                .encode_png()?;
                        aiv_compiler::validate_optional("POST", &png)?;
                        for (k, v) in &mut orig_extras {
                            if k == "POST" {
                                *v = png.clone();
                            }
                        }
                    }
                    let refs: Vec<(&str, Vec<u8>)> = orig_extras
                        .iter()
                        .map(|(k, v)| (k.as_str(), v.clone()))
                        .collect();
                    updated.encode_with_options(3, &refs)?
                };
                write_file_checked(&out_path, &encoded, overwrite)?;
            }
            let lint_report = lint::lint(&updated);
            let res = json!({
                "ok": true,
                "dry_run": dry_run,
                "out": out_path.display().to_string(),
                "patch": outcome,
                "lint": lint_report,
            });
            Ok(json!({
                "content": [{"type": "text", "text": serde_json::to_string_pretty(&res)?}]
            }))
        }
        "aiv_pack_cel" => {
            let out_path = resolve_path(
                root,
                args.get("out")
                    .and_then(Value::as_str)
                    .context("missing out")?,
            )?;
            let overwrite = args
                .get("overwrite")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let fps = parse_fps_rat(args.get("fps").and_then(Value::as_str).unwrap_or("12"))?;
            let looping = args.get("loop").and_then(Value::as_bool).unwrap_or(true);
            let bytes = if let Some(sheet_raw) = args.get("sheet").and_then(Value::as_str) {
                let sheet_path = resolve_path(root, sheet_raw)?;
                let grid = args
                    .get("grid")
                    .and_then(Value::as_str)
                    .context("sheet requires grid COLSxROWS")?;
                let [cols, rows] = parse_size(grid)?;
                let chroma = args
                    .get("chroma_key")
                    .and_then(Value::as_str)
                    .map(|c| -> Result<([u8; 3], u8)> {
                        let tol = args.get("tolerance").and_then(Value::as_u64).unwrap_or(45) as u8;
                        Ok((parse_hex_rgb(c)?, tol))
                    })
                    .transpose()?;
                let raw = bounded(&sheet_path, 64 * MIB)?;
                aiv_assets::cel::encode_sprite_sheet(&raw, cols, rows, fps, looping, chroma, None)?
            } else {
                let frames_arr = args
                    .get("frames")
                    .and_then(Value::as_array)
                    .context("provide either `frames` or `sheet`")?;
                let mut raw_frames = Vec::with_capacity(frames_arr.len());
                for item in frames_arr {
                    let p =
                        resolve_path(root, item.as_str().context("frame path must be string")?)?;
                    raw_frames.push(bounded(&p, 32 * MIB)?);
                }
                ensure!(!raw_frames.is_empty(), "frames list must not be empty");
                let sz = match args.get("size").and_then(Value::as_str) {
                    Some(s) => parse_size(s)?,
                    None => aiv_assets::image_size(&raw_frames[0])?,
                };
                let refs: Vec<&[u8]> = raw_frames.iter().map(Vec::as_slice).collect();
                aiv_assets::cel::encode_frames_mixed(&refs, sz, fps, looping)?
            };
            let info = aiv_assets::cel::inspect(&bytes)?;
            write_file_checked(&out_path, &bytes, overwrite)?;
            let res = json!({
                "ok": true,
                "out": out_path.display().to_string(),
                "bytes": bytes.len(),
                "size": info.size,
                "frames": info.frames,
                "fps": info.fps,
                "loop": info.looping,
            });
            Ok(json!({
                "content": [{"type": "text", "text": serde_json::to_string_pretty(&res)?}]
            }))
        }
        "aiv_export" => {
            let file = resolve_path(
                root,
                args.get("file")
                    .and_then(Value::as_str)
                    .context("missing file")?,
            )?;
            let out_path = resolve_path(
                root,
                args.get("out")
                    .and_then(Value::as_str)
                    .context("missing out")?,
            )?;
            let p = open(&file)?;
            let sz = match args.get("size").and_then(Value::as_str) {
                Some(s) => parse_size(s)?,
                None => p.movie.size,
            };
            let timeline_only = args
                .get("timeline_only")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let ext = out_path.extension().and_then(|e| e.to_str()).unwrap_or("");
            ensure!(
                matches!(ext, "mp4" | "wav" | "fcpxml" | "otio"),
                "aiv_export supports .mp4, .wav, .fcpxml, or .otio"
            );
            if let Some(parent) = out_path.parent()
                && !parent.as_os_str().is_empty()
            {
                fs::create_dir_all(parent)?;
            }
            if out_path.exists() {
                fs::remove_file(&out_path)?;
            }
            let mut extra = json!({});
            match ext {
                "mp4" => aiv_export::video(&p, sz, &out_path, |_| Ok(()))?,
                "wav" => {
                    let parent = out_path
                        .parent()
                        .filter(|p| !p.as_os_str().is_empty())
                        .unwrap_or_else(|| Path::new("."));
                    let mut wav = tempfile::NamedTempFile::new_in(parent)?;
                    aiv_audio::write_wav(&p.movie, &p.assets, &mut wav)?;
                    wav.as_file().sync_all()?;
                    wav.persist(&out_path).map_err(|e| e.error)?;
                }
                "fcpxml" => {
                    let r = aiv_export::nle::export_fcpxml(
                        &p,
                        &out_path,
                        &aiv_export::nle::NleOptions {
                            render_media: !timeline_only,
                            size: Some(sz),
                        },
                    )?;
                    extra = json!({
                        "format": "fcpxml",
                        "scenes": r.scenes,
                        "audio_clips": r.audio_clips,
                        "media_dir": r.media_dir.map(|d| d.display().to_string()),
                    });
                }
                "otio" => {
                    let r = aiv_export::nle::export_otio(
                        &p,
                        &out_path,
                        &aiv_export::nle::NleOptions {
                            render_media: !timeline_only,
                            size: Some(sz),
                        },
                    )?;
                    extra = json!({
                        "format": "otio",
                        "scenes": r.scenes,
                        "audio_clips": r.audio_clips,
                        "media_dir": r.media_dir.map(|d| d.display().to_string()),
                    });
                }
                _ => bail!("aiv_export supports .mp4, .wav, .fcpxml, or .otio outputs"),
            }
            let meta = fs::metadata(&out_path)?;
            let res = json!({
                "ok": true,
                "out": out_path.display().to_string(),
                "bytes": meta.len(),
                "details": extra,
            });
            Ok(json!({
                "content": [{"type": "text", "text": serde_json::to_string_pretty(&res)?}]
            }))
        }
        "aiv_ingest_voice" => {
            let file = resolve_path(
                root,
                args.get("file")
                    .and_then(Value::as_str)
                    .context("missing file")?,
            )?;
            let alias = args
                .get("alias")
                .and_then(Value::as_str)
                .context("missing alias")?
                .to_owned();
            let out_dir = resolve_path(
                root,
                args.get("out_dir")
                    .and_then(Value::as_str)
                    .context("missing out_dir")?,
            )?;
            let captions = args
                .get("captions")
                .and_then(Value::as_str)
                .map(|c| resolve_path(root, c))
                .transpose()?;
            let canvas = match args.get("size").and_then(Value::as_str) {
                Some(s) => parse_size(s)?,
                None => [1280, 720],
            };
            let out_wav = out_dir.join(format!("{alias}.wav"));
            let res = aiv_export::ingest::ingest_voice(
                &file,
                &out_wav,
                &aiv_export::ingest::VoiceIngestOptions {
                    alias,
                    speaker: args
                        .get("speaker")
                        .and_then(Value::as_str)
                        .map(str::to_owned),
                    captions,
                    generator: args
                        .get("generator")
                        .and_then(Value::as_str)
                        .map(str::to_owned),
                    model: args.get("model").and_then(Value::as_str).map(str::to_owned),
                    prompt: args
                        .get("prompt")
                        .and_then(Value::as_str)
                        .map(str::to_owned),
                    canvas,
                },
            )?;
            Ok(json!({
                "content": [{"type": "text", "text": serde_json::to_string_pretty(&res)?}]
            }))
        }
        "aiv_ingest_sheet" => {
            let file = resolve_path(
                root,
                args.get("file")
                    .and_then(Value::as_str)
                    .context("missing file")?,
            )?;
            let alias = args
                .get("alias")
                .and_then(Value::as_str)
                .context("missing alias")?
                .to_owned();
            let grid = args
                .get("grid")
                .and_then(Value::as_str)
                .context("missing grid")?;
            let [cols, rows] = parse_size(grid)?;
            let out_dir = resolve_path(
                root,
                args.get("out_dir")
                    .and_then(Value::as_str)
                    .context("missing out_dir")?,
            )?;
            let auto_key = args
                .get("auto_key")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let chroma_key = args
                .get("chroma_key")
                .and_then(Value::as_str)
                .map(parse_hex_rgb)
                .transpose()?;
            let tolerance = args.get("tolerance").and_then(Value::as_u64).unwrap_or(45) as u8;
            let fps = parse_fps_rat(args.get("fps").and_then(Value::as_str).unwrap_or("12"))?;
            let looping = args.get("loop").and_then(Value::as_bool).unwrap_or(true);
            let frame_limit = args
                .get("frames")
                .and_then(Value::as_u64)
                .map(|v| v as usize);
            let out_cel = out_dir.join(format!("{alias}.aivcel"));
            let res = aiv_export::ingest::ingest_sheet(
                &file,
                &out_cel,
                &aiv_export::ingest::SheetIngestOptions {
                    alias,
                    cols,
                    rows,
                    fps,
                    looping,
                    chroma_key,
                    auto_key,
                    tolerance,
                    frame_limit,
                    generator: args
                        .get("generator")
                        .and_then(Value::as_str)
                        .map(str::to_owned),
                    model: args.get("model").and_then(Value::as_str).map(str::to_owned),
                    prompt: args
                        .get("prompt")
                        .and_then(Value::as_str)
                        .map(str::to_owned),
                },
            )?;
            Ok(json!({
                "content": [{"type": "text", "text": serde_json::to_string_pretty(&res)?}]
            }))
        }
        "aiv_extract_library" => {
            let file = resolve_path(
                root,
                args.get("file")
                    .and_then(Value::as_str)
                    .context("missing file")?,
            )?;
            let out_path = resolve_path(
                root,
                args.get("out")
                    .and_then(Value::as_str)
                    .context("missing out")?,
            )?;
            let name = args.get("name").and_then(Value::as_str);
            let overwrite = args
                .get("overwrite")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let doc = if file.extension().and_then(|e| e.to_str()) == Some("aiv") {
                let project = open(&file)?;
                story::library::extract_from_project(&project, name)?
            } else {
                let raw = bounded(&file, story::library::MAX_LIBRARY_BYTES)?;
                let text = std::str::from_utf8(&raw).context("input JSON must be UTF-8")?;
                let loaded_libs = load_mcp_extra_libraries(root, args)?;
                let extra_refs: Vec<(&str, &str)> = loaded_libs
                    .iter()
                    .map(|(k, v)| (k.as_str(), v.as_str()))
                    .collect();
                let mut lib_dirs = Vec::new();
                if let Some(dir) = args
                    .get("assets_dir")
                    .and_then(Value::as_str)
                    .map(|p| resolve_path(root, p))
                    .transpose()?
                {
                    lib_dirs.push(dir);
                }
                if let Some(parent) = file.parent()
                    && parent.starts_with(root)
                {
                    lib_dirs.push(parent.to_path_buf());
                }
                lib_dirs.push(root.to_path_buf());
                story::library::extract_from_story(
                    text,
                    &extra_refs,
                    |lib_name| load_mcp_named_library(root, lib_name, &lib_dirs),
                    name,
                )?
            };
            let pretty = serde_json::to_string_pretty(&doc)?;
            write_file_checked(&out_path, pretty.as_bytes(), overwrite)?;
            let summary = story::library::inspect(&pretty)?;
            let res = json!({
                "ok": true,
                "out": out_path.display().to_string(),
                "bytes": pretty.len(),
                "summary": summary,
            });
            Ok(json!({
                "content": [{"type": "text", "text": serde_json::to_string_pretty(&res)?}]
            }))
        }
        "aiv_inspect_library" => {
            let file = resolve_path(
                root,
                args.get("file")
                    .and_then(Value::as_str)
                    .context("missing file")?,
            )?;
            let raw = bounded(&file, story::library::MAX_LIBRARY_BYTES)?;
            let text = std::str::from_utf8(&raw).context("library JSON must be UTF-8")?;
            let summary = story::library::inspect(text)?;
            Ok(json!({
                "content": [{"type": "text", "text": serde_json::to_string_pretty(&summary)?}]
            }))
        }
        "aiv_get_director_notes" => {
            let file = resolve_path(
                root,
                args.get("file")
                    .and_then(Value::as_str)
                    .context("missing file")?,
            )?;
            let status_filter = args.get("status").and_then(Value::as_str).unwrap_or("open");
            let is_aiv = file.extension().and_then(|e| e.to_str()) == Some("aiv");
            let notes_path = if is_aiv {
                aiv_compiler::notes::sidecar_path(&file)
            } else {
                file.clone()
            };
            let book = aiv_compiler::notes::load(&notes_path)?;
            let filtered: Vec<_> = book
                .notes
                .iter()
                .filter(|n| match status_filter {
                    "open" => n.status == aiv_compiler::notes::NoteStatus::Open,
                    "resolved" => n.status == aiv_compiler::notes::NoteStatus::Resolved,
                    "all" => true,
                    _ => true,
                })
                .cloned()
                .collect();
            let mut payload = json!({
                "notes_file": notes_path.display().to_string(),
                "total": book.notes.len(),
                "open": book.notes.iter().filter(|n| n.status == aiv_compiler::notes::NoteStatus::Open).count(),
                "resolved": book.notes.iter().filter(|n| n.status == aiv_compiler::notes::NoteStatus::Resolved).count(),
                "notes": filtered,
                "locks": book.locks,
            });
            if is_aiv && file.exists() {
                let proj = open(&file)?;
                payload["current_source_sha256"] = json!(hash(proj.source.as_bytes()));
                payload["movie_title"] = json!(proj.movie.title);
            }
            Ok(json!({
                "content": [{"type": "text", "text": serde_json::to_string_pretty(&payload)?}]
            }))
        }
        "aiv_resolve_note" => {
            let file = resolve_path(
                root,
                args.get("file")
                    .and_then(Value::as_str)
                    .context("missing file")?,
            )?;
            let note_id = args
                .get("note_id")
                .and_then(Value::as_str)
                .context("missing note_id")?;
            let reopen = args.get("reopen").and_then(Value::as_bool).unwrap_or(false);
            let resolution = args
                .get("resolution")
                .and_then(Value::as_str)
                .map(str::to_owned);
            let notes_path = if file.extension().and_then(|e| e.to_str()) == Some("aiv") {
                aiv_compiler::notes::sidecar_path(&file)
            } else {
                file
            };
            let mut book = aiv_compiler::notes::load(&notes_path)?;
            let updated = if reopen {
                book.reopen(note_id)?.clone()
            } else {
                book.resolve(note_id, resolution)?.clone()
            };
            aiv_compiler::notes::save(&notes_path, &book)?;
            let res = json!({
                "ok": true,
                "notes_file": notes_path.display().to_string(),
                "note": updated,
            });
            Ok(json!({
                "content": [{"type": "text", "text": serde_json::to_string_pretty(&res)?}]
            }))
        }
        "aiv_gen_sfx" => {
            let preset = args
                .get("preset")
                .and_then(Value::as_str)
                .context("missing preset")?;
            let duration = args.get("duration").and_then(Value::as_f64);
            let pitch = args.get("pitch").and_then(Value::as_f64).unwrap_or(1.0);
            let seed = args.get("seed").and_then(Value::as_u64).unwrap_or(1);
            let out_path = resolve_path(
                root,
                args.get("out")
                    .and_then(Value::as_str)
                    .context("missing out")?,
            )?;
            let overwrite = args
                .get("overwrite")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let wav = aiv_audio::synth::render_sfx(preset, duration, pitch, seed)?;
            let parsed = aiv_audio::parse(&wav)?;
            let dur = parsed.frames() as f64 / f64::from(aiv_audio::synth::SAMPLE_RATE);
            write_file_checked(&out_path, &wav, overwrite)?;
            let res = json!({
                "ok": true,
                "kind": "sfx",
                "preset": preset,
                "duration_sec": (dur * 1000.0).round() / 1000.0,
                "bytes": wav.len(),
                "out": out_path.display().to_string(),
            });
            Ok(json!({
                "content": [{"type": "text", "text": serde_json::to_string_pretty(&res)?}]
            }))
        }
        "aiv_gen_music" => {
            let mood = args
                .get("mood")
                .and_then(Value::as_str)
                .context("missing mood")?;
            let bpm = args.get("bpm").and_then(Value::as_f64).unwrap_or(132.0);
            let duration = args.get("duration").and_then(Value::as_f64).unwrap_or(8.0);
            let seed = args.get("seed").and_then(Value::as_u64).unwrap_or(1);
            let out_path = resolve_path(
                root,
                args.get("out")
                    .and_then(Value::as_str)
                    .context("missing out")?,
            )?;
            let overwrite = args
                .get("overwrite")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let wav = aiv_audio::synth::render_music(mood, bpm, duration, seed)?;
            let parsed = aiv_audio::parse(&wav)?;
            let dur = parsed.frames() as f64 / f64::from(aiv_audio::synth::SAMPLE_RATE);
            write_file_checked(&out_path, &wav, overwrite)?;
            let res = json!({
                "ok": true,
                "kind": "music",
                "mood": mood,
                "bpm": bpm,
                "duration_sec": (dur * 1000.0).round() / 1000.0,
                "bytes": wav.len(),
                "out": out_path.display().to_string(),
            });
            Ok(json!({
                "content": [{"type": "text", "text": serde_json::to_string_pretty(&res)?}]
            }))
        }
        "aiv_gen_tts" => {
            let text = args
                .get("text")
                .and_then(Value::as_str)
                .context("missing text")?;
            let voice = args.get("voice").and_then(Value::as_str).unwrap_or("hero");
            let rate = args.get("rate").and_then(Value::as_f64).unwrap_or(1.0);
            let engine = args
                .get("engine")
                .and_then(Value::as_str)
                .unwrap_or("builtin");
            let out_path = resolve_path(
                root,
                args.get("out")
                    .and_then(Value::as_str)
                    .context("missing out")?,
            )?;
            let overwrite = args
                .get("overwrite")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let tts = aiv_audio::tts::synthesize(text, voice, engine, rate)?;
            write_file_checked(&out_path, &tts.wav, overwrite)?;
            let visemes: Vec<Value> = tts
                .visemes
                .iter()
                .map(|v| {
                    json!({
                        "start_sec": (v.start_sec * 1000.0).round() / 1000.0,
                        "end_sec": (v.end_sec * 1000.0).round() / 1000.0,
                        "viseme": v.viseme,
                    })
                })
                .collect();
            let res = json!({
                "ok": true,
                "kind": "tts",
                "engine": tts.engine_used,
                "voice": voice,
                "duration_sec": (tts.duration_sec * 1000.0).round() / 1000.0,
                "bytes": tts.wav.len(),
                "visemes": visemes,
                "out": out_path.display().to_string(),
            });
            Ok(json!({
                "content": [{"type": "text", "text": serde_json::to_string_pretty(&res)?}]
            }))
        }
        "aiv_gen_mesh" => {
            let out_path = resolve_path(
                root,
                args.get("out")
                    .and_then(Value::as_str)
                    .context("missing out")?,
            )?;
            let overwrite = args
                .get("overwrite")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let primary_rgb = args
                .get("color")
                .and_then(Value::as_str)
                .map(parse_hex_rgb)
                .transpose()?;
            let accent_rgb = args
                .get("accent")
                .and_then(Value::as_str)
                .map(parse_hex_rgb)
                .transpose()?;
            let outline = args.get("outline").and_then(Value::as_f64).unwrap_or(2.2) as f32;
            let mesh = if let Some(obj_raw) = args.get("obj").and_then(Value::as_str) {
                let obj_path = resolve_path(root, obj_raw)?;
                let raw = bounded(&obj_path, 16 * MIB)?;
                let text = std::str::from_utf8(&raw).context("OBJ file must be UTF-8")?;
                let mat = aiv_assets::mesh::material_from_rgb(
                    primary_rgb.unwrap_or([215, 200, 178]),
                    outline,
                    false,
                );
                aiv_assets::mesh::parse_obj(text, mat)?
            } else {
                let preset = args
                    .get("preset")
                    .and_then(Value::as_str)
                    .unwrap_or("pirate-ship");
                aiv_assets::mesh::preset(preset, primary_rgb, accent_rgb)?
            };
            let bytes = aiv_assets::mesh::encode(&mesh)?;
            let info = aiv_assets::mesh::inspect(&bytes)?;
            write_file_checked(&out_path, &bytes, overwrite)?;
            let res = json!({
                "ok": true,
                "kind": "mesh",
                "vertices": info.vertices,
                "triangles": info.triangles,
                "materials": info.materials,
                "bytes": bytes.len(),
                "out": out_path.display().to_string(),
            });
            Ok(json!({
                "content": [{"type": "text", "text": serde_json::to_string_pretty(&res)?}]
            }))
        }
        other => bail!("unknown tool '{other}'"),
    }
}

fn handle_request(root: &Path, req: &Value) -> Option<Value> {
    let id = req.get("id").cloned();
    let method = req.get("method").and_then(Value::as_str).unwrap_or("");
    let params = req.get("params").cloned().unwrap_or(Value::Null);

    // Notifications (no id) never return a JSON-RPC response.
    let id = id?;

    let result: Result<Value> = match method {
        "initialize" => Ok(json!({
            "protocolVersion": "2024-11-05",
            "capabilities": {
                "tools": {},
                "resources": {},
                "prompts": {}
            },
            "serverInfo": {
                "name": "omega-aiv",
                "version": env!("CARGO_PKG_VERSION")
            }
        })),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": tools_schema() })),
        "tools/call" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            match call_tool(root, name, &args) {
                Ok(v) => Ok(v),
                Err(e) => Ok(json!({
                    "isError": true,
                    "content": [{"type": "text", "text": format!("{e:#}")}]
                })),
            }
        }
        "resources/list" => Ok(json!({
            "resources": [
                {"uri": "aiv://prompts/cinema", "name": "Cinema 2D Authoring Prompt", "mimeType": "text/plain"},
                {"uri": "aiv://prompts/directions", "name": "Directions & Cast Prompt", "mimeType": "text/plain"},
                {"uri": "aiv://prompts/full", "name": "Full Omega AIV Prompt", "mimeType": "text/plain"},
                {"uri": "aiv://schema/story", "name": "Storyboard JSON Schema", "mimeType": "application/schema+json"},
                {"uri": "aiv://examples/cinema_harbor", "name": "The Paper Lantern Cinema Showcase", "mimeType": "application/json"},
                {"uri": "aiv://skill/omega-aiv", "name": "Omega AIV Agent Skill (SKILL.md)", "mimeType": "text/markdown"}
            ]
        })),
        "resources/read" => {
            let uri = params.get("uri").and_then(Value::as_str).unwrap_or("");
            let (mime, text) = match uri {
                "aiv://prompts/cinema" => ("text/plain", story::CINEMA_PROMPT),
                "aiv://prompts/directions" => ("text/plain", story::DIRECTIONS_PROMPT),
                "aiv://prompts/full" => ("text/plain", story::PROMPT),
                "aiv://schema/story" => ("application/schema+json", story::SCHEMA),
                "aiv://examples/cinema_harbor" => ("application/json", story::CINEMA_SAMPLE),
                "aiv://skill/omega-aiv" => (
                    "text/markdown",
                    include_str!("../../../skills/omega-aiv/SKILL.md"),
                ),
                _ => {
                    return Some(json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "error": {"code": -32602, "message": format!("unknown resource URI '{uri}'")}
                    }));
                }
            };
            Ok(json!({
                "contents": [{"uri": uri, "mimeType": mime, "text": text}]
            }))
        }
        "prompts/list" => Ok(json!({
            "prompts": [
                {
                    "name": "author_cinema_2d",
                    "description": "Direct a movie-grade 2D animated short using Omega AIV RC56 cinema primitives.",
                    "arguments": [{"name": "brief", "description": "Story concept, mood, and duration.", "required": true}]
                },
                {
                    "name": "author_directions",
                    "description": "Direct a fast multi-character Cast or Directions animated story.",
                    "arguments": [{"name": "brief", "description": "Dialogue or scene directions brief.", "required": true}]
                }
            ]
        })),
        "prompts/get" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let brief = params
                .get("arguments")
                .and_then(|a| a.get("brief"))
                .and_then(Value::as_str)
                .unwrap_or("Create a short atmospheric animated scene.");
            let sys = match name {
                "author_cinema_2d" => story::CINEMA_PROMPT,
                "author_directions" => story::DIRECTIONS_PROMPT,
                _ => {
                    return Some(json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "error": {"code": -32602, "message": format!("unknown prompt '{name}'")}
                    }));
                }
            };
            Ok(json!({
                "description": format!("Omega AIV prompt ({name})"),
                "messages": [
                    {"role": "user", "content": {"type": "text", "text": format!("{sys}\n\nBrief: {brief}")}}
                ]
            }))
        }
        other => {
            return Some(json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": {"code": -32601, "message": format!("method not found: {other}")}
            }));
        }
    };

    Some(match result {
        Ok(res) => json!({ "jsonrpc": "2.0", "id": id, "result": res }),
        Err(e) => json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": {"code": -32000, "message": format!("{e:#}")}
        }),
    })
}

/// Run the newline-delimited JSON-RPC 2.0 MCP server over stdin/stdout.
pub fn serve(root: Option<PathBuf>) -> Result<()> {
    let root = match root {
        Some(p) => {
            fs::canonicalize(&p).with_context(|| format!("invalid MCP root {}", p.display()))?
        }
        None => std::env::current_dir()?,
    };
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    for line in stdin.lock().lines() {
        let line = line?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let response = match serde_json::from_str::<Value>(trimmed) {
            Ok(req) => handle_request(&root, &req),
            Err(e) => Some(json!({
                "jsonrpc": "2.0",
                "id": Value::Null,
                "error": {"code": -32700, "message": format!("parse error: {e}")}
            })),
        };
        if let Some(resp) = response {
            writeln!(out, "{}", serde_json::to_string(&resp)?)?;
            out.flush()?;
        }
    }
    Ok(())
}
