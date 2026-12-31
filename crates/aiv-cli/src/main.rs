mod mcp;
use aiv_compiler::{bounded, compile, open};
use aiv_container::{Document, MIB, save};
use aiv_render_cpu::render;
use anyhow::{Context, Result, bail, ensure};
use clap::{Args, Parser, Subcommand};
use serde_json::json;
use std::{fs, path::PathBuf};
#[derive(Parser)]
#[command(version, about = "Omega AIV offline video compiler")]
struct Cli {
    #[command(subcommand)]
    action: Action,
}
#[derive(Args)]
#[group(required = true, multiple = false)]
struct View {
    #[arg(long)]
    manifest: bool,
    #[arg(long)]
    source: bool,
    #[arg(long)]
    scene: Option<String>,
    #[arg(long)]
    provenance: bool,
    /// Inspect computed world-space bounding boxes, pivots, and audio stats at a timestamp (e.g. 2.0s).
    #[arg(long)]
    layout: Option<String>,
}
#[derive(Subcommand)]
enum Action {
    /// Generate editable AIV from a storyboard. Use - for stdin.
    Story {
        /// Local JSON file, or - for stdin.
        #[arg(required_unless_present_any=["prompt","schema","example"])]
        file: Option<PathBuf>,
        /// Resolve named images, videos and WAV tracks only inside this user-selected folder.
        #[arg(long,conflicts_with_all=["prompt","schema","example"])]
        assets: Option<PathBuf>,
        /// Merge one or more reusable Show Bible asset library JSON files (repeatable).
        #[arg(long = "library", conflicts_with_all = ["prompt", "schema", "example"])]
        libraries: Vec<PathBuf>,
        /// Print copyable instructions for a text model (optional mode: full, cinema, directions).
        #[arg(long,num_args=0..=1,default_missing_value="full",conflicts_with_all=["file","schema","example","out","json"])]
        prompt: Option<String>,
        /// Print the storyboard JSON Schema.
        #[arg(long,conflicts_with_all=["file","example","out","json"])]
        schema: bool,
        /// Print a complete example storyboard (optional mode: default, cinema).
        #[arg(long,num_args=0..=1,default_missing_value="default",conflicts_with_all=["file","out","json"])]
        example: Option<String>,
        /// Write .aiv, editable .txt or expanded .json for directions and Cast scripts.
        #[arg(long)]
        out: Option<PathBuf>,
        /// Embed an optional POST poster PNG rendered at the midpoint frame (for .aiv output).
        #[arg(long)]
        poster: bool,
        /// Embed an optional PROV provenance JSON file (for .aiv output).
        #[arg(long)]
        provenance: Option<PathBuf>,
        /// Return a JSON validation result instead of printing source.
        #[arg(long)]
        json: bool,
    },
    Init {
        project: PathBuf,
    },
    Import {
        file: PathBuf,
        #[arg(long = "as")]
        alias: String,
        #[arg(long)]
        project: PathBuf,
    },
    Compile {
        project: PathBuf,
        #[arg(long)]
        out: PathBuf,
        #[arg(long, default_value = "core2d")]
        profile: String,
        /// Embed an optional POST poster PNG rendered at the midpoint frame.
        #[arg(long)]
        poster: bool,
        /// Embed an optional PROV provenance JSON object file.
        #[arg(long)]
        provenance: Option<PathBuf>,
        /// Emit machine-readable JSON summary and diagnostics.
        #[arg(long)]
        json: bool,
    },
    /// Re-compress an existing .aiv container with selectable zstd presets and optional chunks.
    Optimize {
        file: PathBuf,
        #[arg(long, default_value = "balanced")]
        preset: String,
        /// Embed or refresh an optional POST poster PNG chunk.
        #[arg(long)]
        poster: bool,
        /// Embed or replace an optional PROV provenance JSON chunk.
        #[arg(long)]
        provenance: Option<PathBuf>,
        #[arg(long)]
        out: PathBuf,
        /// Atomically overwrite an existing output file (supports in-place optimization).
        #[arg(long)]
        force: bool,
        #[arg(long)]
        json: bool,
    },
    /// Rebuild damaged IR or time maps into a new file.
    Repair {
        file: PathBuf,
        #[arg(long)]
        out: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Time evenly spaced frame seeks including the final frame.
    Benchmark {
        file: PathBuf,
        #[arg(long,default_value_t=12,value_parser=clap::value_parser!(u64).range(1..=240))]
        samples: u64,
        #[arg(long, default_value = "320x180")]
        size: String,
        #[arg(long)]
        json: bool,
    },
    Validate {
        file: PathBuf,
        #[arg(long)]
        strict: bool,
        #[arg(long)]
        json: bool,
    },
    Inspect {
        file: PathBuf,
        #[command(flatten)]
        view: View,
        #[arg(long)]
        json: bool,
    },
    Render {
        file: PathBuf,
        #[arg(long)]
        out: PathBuf,
        #[arg(long)]
        at: Option<String>,
        #[arg(long)]
        size: Option<String>,
        /// For .fcpxml / .otio timelines: write timeline file without rendering MP4/WAV media stems.
        #[arg(long)]
        timeline_only: bool,
    },
    /// Open the native AIV player.
    Play {
        file: PathBuf,
        #[arg(long)]
        exit_at_end: bool,
    },
    /// Apply a source-hash-guarded color change.
    Edit {
        file: PathBuf,
        #[arg(long)]
        patch: PathBuf,
        #[arg(long)]
        out: PathBuf,
        #[arg(long)]
        dry_run: bool,
    },
    Extract {
        file: PathBuf,
        #[arg(long, required_unless_present = "poster", conflicts_with = "poster")]
        asset: Option<String>,
        /// Extract the optional POST poster PNG chunk.
        #[arg(long, conflicts_with = "asset")]
        poster: bool,
        #[arg(long)]
        out: PathBuf,
    },
    /// Pack transparent PNG/SVG frames or a grid sprite sheet into a lossless RGBA .aivcel flipbook.
    PackCel {
        /// Ordered input PNG or SVG frame files (or a single sprite-sheet PNG with --sheet).
        #[arg(required = true)]
        frames: Vec<PathBuf>,
        /// Slice a single sprite-sheet PNG into COLSxROWS ordered frames (e.g. 4x2).
        #[arg(long)]
        sheet: Option<String>,
        /// Optional #RRGGBB chroma-key background color to key out when slicing a sprite sheet.
        #[arg(long)]
        chroma_key: Option<String>,
        /// Color-distance tolerance (1-255) for --chroma-key (default 45).
        #[arg(long, default_value_t = 45)]
        tolerance: u8,
        /// Frame rate (integer or num/den, default 12 for classic "on 2s" at 24fps).
        #[arg(long, default_value = "12")]
        fps: String,
        /// Target WxH dimensions (required when rasterizing SVGs at custom resolution).
        #[arg(long)]
        size: Option<String>,
        /// Loop the cel sequence continuously across longer spans.
        #[arg(long = "loop")]
        looping: bool,
        #[arg(long)]
        out: PathBuf,
    },
    /// Run deterministic spatial, rig-connectivity, text safe-margin, and audio linting.
    Lint {
        file: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Render a timestamped multi-frame contact sheet PNG (with optional layout debug overlays).
    Sheet {
        file: PathBuf,
        #[arg(long)]
        out: PathBuf,
        #[arg(long, default_value_t = 6, value_parser = clap::value_parser!(u64).range(1..=24))]
        samples: u64,
        #[arg(long, default_value_t = 3, value_parser = clap::value_parser!(u64).range(1..=6))]
        cols: u64,
        #[arg(long, default_value = "426x240")]
        tile_size: String,
        /// Draw bounding boxes, pivot crosshairs, and 5% title-safe margins on each panel.
        #[arg(long)]
        overlay: bool,
        #[arg(long)]
        json: bool,
    },
    /// Apply a hash-guarded semantic patch to an .aiv movie or RFC 6902 patch to a storyboard .json.
    Patch {
        file: PathBuf,
        #[arg(long)]
        patch: PathBuf,
        #[arg(long)]
        out: Option<PathBuf>,
        #[arg(long)]
        dry_run: bool,
        #[arg(long)]
        force: bool,
        #[arg(long)]
        json: bool,
    },
    /// Ingest external AI-generated voiceovers, subtitles, or sprite sheets into inert AIV assets + PROV.
    Ingest {
        #[command(subcommand)]
        kind: IngestAction,
    },
    /// Print or install the omega-aiv Agent Skill bundle for Claude Code, Codex, Cursor, and Gemini CLI.
    Skill {
        /// Print SKILL.md to stdout.
        #[arg(long, required_unless_present = "install", conflicts_with = "install")]
        print: bool,
        /// Install omega-aiv/SKILL.md and references/ into this skills directory (e.g. ~/.claude/skills).
        #[arg(long, conflicts_with = "print")]
        install: Option<PathBuf>,
    },
    /// Extract or inspect reusable Show Bible asset libraries (.json) from .aiv movies or storyboards.
    Library {
        #[command(subcommand)]
        kind: LibraryAction,
    },
    /// Start the Model Context Protocol (MCP) JSON-RPC 2.0 stdio server for AI agents.
    Mcp {
        /// Workspace root directory allowed for MCP file operations (defaults to CWD).
        #[arg(long)]
        root: Option<PathBuf>,
    },
    /// Built-in offline generators for anime SFX, BPM-locked BGM, TTS + lip-sync visemes, and toon 3D meshes.
    Gen {
        #[command(subcommand)]
        kind: GenAction,
    },
}

#[derive(Subcommand)]
enum LibraryAction {
    /// Extract reusable characters, components, props, art, cels, and looks from an .aiv movie or storyboard .json.
    Extract {
        file: PathBuf,
        #[arg(long)]
        out: PathBuf,
        /// Optional Show Bible name (defaults to the movie/story title).
        #[arg(long)]
        name: Option<String>,
        /// Additional Show Bible libraries to merge when extracting from a storyboard .json.
        #[arg(long = "library")]
        libraries: Vec<PathBuf>,
        /// Optional directory for resolving referenced libraries when extracting from a storyboard .json.
        #[arg(long)]
        assets: Option<PathBuf>,
        /// Overwrite output file if it already exists.
        #[arg(long)]
        force: bool,
        #[arg(long)]
        json: bool,
    },
    /// List reusable art, cels, components (with overridable part IDs), rigs, environments, and looks in a Show Bible.
    Inspect {
        file: PathBuf,
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand)]
enum IngestAction {
    /// Normalize TTS audio (WAV/MP3/M4A/OGG/FLAC) to 48kHz PCM16 WAV + timed captions (.srt/.vtt/JSON) + PROV.
    Voice {
        file: PathBuf,
        #[arg(long)]
        alias: String,
        #[arg(long)]
        out_dir: PathBuf,
        #[arg(long)]
        captions: Option<PathBuf>,
        #[arg(long)]
        speaker: Option<String>,
        #[arg(long, default_value = "1280x720")]
        size: String,
        #[arg(long)]
        generator: Option<String>,
        #[arg(long)]
        model: Option<String>,
        #[arg(long)]
        prompt: Option<String>,
        #[arg(long)]
        provenance_out: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    /// Slice and optionally auto-key an AI sprite sheet (PNG/JPG/WebP) into a lossless RGBA .aivcel + PROV.
    Sheet {
        file: PathBuf,
        #[arg(long)]
        alias: String,
        #[arg(long)]
        grid: String,
        #[arg(long)]
        out_dir: PathBuf,
        #[arg(long)]
        auto_key: bool,
        #[arg(long)]
        chroma_key: Option<String>,
        #[arg(long, default_value_t = 45)]
        tolerance: u8,
        #[arg(long, default_value = "12")]
        fps: String,
        #[arg(long = "loop")]
        looping: bool,
        #[arg(long)]
        frames: Option<usize>,
        #[arg(long)]
        generator: Option<String>,
        #[arg(long)]
        model: Option<String>,
        #[arg(long)]
        prompt: Option<String>,
        #[arg(long)]
        provenance_out: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    /// Build a consolidated PROV provenance manifest for generated local assets.
    Provenance {
        #[arg(required = true)]
        files: Vec<PathBuf>,
        #[arg(long)]
        out: PathBuf,
        #[arg(long)]
        generator: Option<String>,
        #[arg(long)]
        model: Option<String>,
        #[arg(long)]
        prompt: Option<String>,
        #[arg(long)]
        json: bool,
    },
}
#[derive(Subcommand)]
enum GenAction {
    /// Synthesize a 48kHz stereo anime SFX WAV (sword-slash, haki-boom, explosion, taiko-hit, ocean-waves, ...).
    Sfx {
        /// SFX preset name (e.g. sword-slash, metal-clash, haki-boom, explosion, taiko-hit, ocean-waves).
        #[arg(long)]
        preset: String,
        /// Optional duration in seconds (uses preset default if omitted).
        #[arg(long)]
        duration: Option<f64>,
        /// Pitch multiplier (0.25-4.0, default 1.0).
        #[arg(long, default_value_t = 1.0)]
        pitch: f64,
        /// Deterministic RNG seed.
        #[arg(long, default_value_t = 1)]
        seed: u64,
        #[arg(long)]
        out: PathBuf,
        #[arg(long)]
        force: bool,
        #[arg(long)]
        json: bool,
    },
    /// Synthesize a BPM-locked multi-track anime background score WAV.
    Music {
        /// Mood preset: pirate-adventure, anime-battle, emotional, mystery, victory.
        #[arg(long)]
        mood: String,
        /// Tempo in beats per minute (60-200).
        #[arg(long, default_value_t = 132.0)]
        bpm: f64,
        /// Duration in seconds (1.0-60.0).
        #[arg(long, default_value_t = 8.0)]
        duration: f64,
        /// Deterministic RNG seed.
        #[arg(long, default_value_t = 1)]
        seed: u64,
        #[arg(long)]
        out: PathBuf,
        #[arg(long)]
        force: bool,
        #[arg(long)]
        json: bool,
    },
    /// Generate offline voice dialogue WAV + automatic anime mouth lip-sync visemes (closed|A|E|I|O|U).
    Tts {
        /// Spoken dialogue line.
        #[arg(long)]
        text: String,
        /// Voice profile: hero, deep, bright, narrator (or piper/espeak voice name).
        #[arg(long, default_value = "hero")]
        voice: String,
        /// Speech rate multiplier (0.5-2.0, default 1.0).
        #[arg(long, default_value_t = 1.0)]
        rate: f64,
        /// TTS engine: builtin (100% offline deterministic), auto (piper -> espeak -> builtin), piper, espeak.
        #[arg(long, default_value = "builtin")]
        engine: String,
        #[arg(long)]
        out: PathBuf,
        #[arg(long)]
        force: bool,
        #[arg(long)]
        json: bool,
    },
    /// Generate an inert toon-shaded 3D .aivmesh from a built-in anime preset or Wavefront .obj file.
    Mesh {
        /// Built-in preset: pirate-ship, island, sword, treasure-chest, lantern, cube, sphere, cylinder, cone, torus.
        #[arg(long, required_unless_present = "obj", conflicts_with = "obj")]
        preset: Option<String>,
        /// Import a Wavefront .obj mesh file into cel-shaded .aivmesh.
        #[arg(long, conflicts_with = "preset")]
        obj: Option<PathBuf>,
        /// Optional primary base color (#RRGGBB).
        #[arg(long)]
        color: Option<String>,
        /// Optional accent color (#RRGGBB, for presets).
        #[arg(long)]
        accent: Option<String>,
        /// Anime ink outline width for OBJ imports (0.0-16.0, default 2.2).
        #[arg(long, default_value_t = 2.2)]
        outline: f32,
        #[arg(long)]
        out: PathBuf,
        #[arg(long)]
        force: bool,
        #[arg(long)]
        json: bool,
    },
}
fn parse_hex_rgb(s: &str) -> Result<[u8; 3]> {
    let hex = s.trim().trim_start_matches('#');
    ensure!(
        hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()),
        "expected #RRGGBB color, got '{s}'"
    );
    let v = u32::from_str_radix(hex, 16)?;
    Ok([(v >> 16) as u8, (v >> 8) as u8, v as u8])
}
fn verify_media(p: &aiv_compiler::Project) -> Result<()> {
    for (name, b) in &p.assets {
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
            aiv_assets::mesh::decode(b).with_context(|| format!("Decode 3D mesh {name}"))?;
        }
    }

    Ok(())
}
fn render_poster(p: &aiv_compiler::Project) -> Result<Vec<u8>> {
    let [w, h] = p.movie.size;
    let factor = (640. / w as f64).min(360. / h as f64).min(1.);
    let size = [w, h].map(|n| ((n as f64 * factor).round() as u32).max(1));
    let mid = p.movie.frames() / 2;
    let png = render(&p.movie, &p.assets, p.movie.tick(mid), size)
        .and_then(|frame| Ok(frame.encode_png()?))
        .context("render poster")?;
    aiv_compiler::validate_optional("POST", &png)?;
    Ok(png)
}
fn load_provenance(path: &std::path::Path) -> Result<Vec<u8>> {
    let raw = bounded(path, MIB)?;
    aiv_compiler::validate_optional("PROV", &raw)?;
    Ok(raw)
}
fn dimensions(s: &str) -> Result<[u32; 2]> {
    let (a, b) = s.split_once('x').context("expected WxH")?;
    Ok([a.parse()?, b.parse()?])
}
fn load_extra_libraries(paths: &[PathBuf]) -> Result<Vec<(String, String)>> {
    let mut out = Vec::with_capacity(paths.len());
    for p in paths {
        let raw = bounded(p, aiv_compiler::story::library::MAX_LIBRARY_BYTES)
            .with_context(|| format!("read library '{}'", p.display()))?;
        let text = String::from_utf8(raw)
            .with_context(|| format!("library '{}' must be UTF-8 JSON", p.display()))?;
        let label = p
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("library")
            .to_owned();
        out.push((label, text));
    }
    Ok(out)
}
fn load_confined_library(name: &str, search_dirs: &[PathBuf]) -> Result<String> {
    let clean = aiv_compiler::story::library::validate_name(name)?;
    let candidates: Vec<String> = if clean.ends_with(".json") || clean.ends_with(".JSON") {
        vec![clean]
    } else {
        vec![format!("{clean}.json"), clean]
    };
    for raw_dir in search_dirs {
        let Ok(dir) = raw_dir.canonicalize() else {
            continue;
        };
        for cand in &candidates {
            let candidate = dir.join(cand);
            if candidate.is_file() {
                let real = candidate.canonicalize()?;
                ensure!(
                    real.starts_with(&dir),
                    "library '{name}' escapes allowed directory"
                );
                let raw = bounded(&real, aiv_compiler::story::library::MAX_LIBRARY_BYTES)?;
                return String::from_utf8(raw)
                    .with_context(|| format!("library '{name}' must be UTF-8 JSON"));
            }
        }
    }
    bail!(
        "library '{name}' not found (pass --library PATH or place {name}.json next to the storyboard or in --assets)"
    )
}
fn run(action: Action) -> Result<()> {
    match action {
        Action::Story {
            file,
            assets,
            libraries,
            prompt,
            schema,
            example,
            out,
            poster,
            provenance,
            json,
        } => {
            use aiv_compiler::story;
            use std::io::Read;
            if let Some(mode) = prompt {
                print!("{}", story::prompt_for(&mode)?);
                return Ok(());
            }
            if schema {
                print!("{}", story::SCHEMA);
                return Ok(());
            }
            if let Some(mode) = example {
                print!(
                    "{}",
                    match mode.trim().to_ascii_lowercase().as_str() {
                        "default" | "basic" => story::SAMPLE,
                        "cinema" | "2d" | "movie" => story::CINEMA_SAMPLE,
                        other => bail!("unknown example mode '{other}'. Use default or cinema"),
                    }
                );
                return Ok(());
            }
            let path = file.context("expected a storyboard")?;
            let data = if path == std::path::Path::new("-") {
                let mut buf = Vec::new();
                std::io::stdin()
                    .take((MIB + 1) as u64)
                    .read_to_end(&mut buf)?;
                ensure!(buf.len() <= MIB, "file budget exceeded");
                buf
            } else {
                bounded(&path, MIB)?
            };
            let loaded_libs = load_extra_libraries(&libraries)?;
            let extra_refs: Vec<(&str, &str)> = loaded_libs
                .iter()
                .map(|(k, v)| (k.as_str(), v.as_str()))
                .collect();
            let mut lib_dirs = Vec::new();
            if let Some(dir) = &assets {
                lib_dirs.push(dir.clone());
            }
            if path != std::path::Path::new("-")
                && let Some(parent) = path.parent()
                && !parent.as_os_str().is_empty()
            {
                lib_dirs.push(parent.to_path_buf());
            } else if path != std::path::Path::new("-") {
                lib_dirs.push(PathBuf::from("."));
            }
            let (p, plan) = story::compile_with_libraries(
                std::str::from_utf8(&data)?,
                &extra_refs,
                |name| {
                    let dir = assets
                        .as_ref()
                        .context("attach files using --assets DIRECTORY")?
                        .canonicalize()?;
                    let mut found = [
                        "png", "jpg", "jpeg", "svg", "wav", "aivmj", "aivcel", "aivmesh", "ttf",
                        "otf", "mp4", "mov", "webm", "mkv",
                    ]
                    .into_iter()
                    .map(|ext| dir.join(format!("{name}.{ext}")))
                    .filter(|p| p.is_file());
                    let path = found
                        .next()
                        .context("expected a named local image, video, cel, mesh, font or WAV")?
                        .canonicalize()?;
                    ensure!(found.next().is_none(), "ambiguous image alias");
                    ensure!(path.starts_with(&dir), "image outside selected directory");
                    aiv_export::import::story_asset(bounded(&path, 64 * MIB)?)
                },
                |lib_name| load_confined_library(lib_name, &lib_dirs),
            )?;
            if let Some(dest) = out {
                match dest.extension().and_then(|x| x.to_str()) {
                    Some("aiv") => {
                        let mut optional: Vec<(&str, Vec<u8>)> = Vec::new();
                        if poster {
                            optional.push(("POST", render_poster(&p)?));
                        }
                        if let Some(prov) = provenance.as_deref() {
                            optional.push(("PROV", load_provenance(prov)?));
                        }
                        let encoded = if optional.is_empty() {
                            p.encode()?
                        } else {
                            p.encode_with_options(3, &optional)?
                        };
                        save(&dest, &encoded, true)?;
                    }
                    Some("txt") => save(&dest, p.source.as_bytes(), false)?,
                    Some("json") => save(
                        &dest,
                        plan.as_ref()
                            .context(".json output requires directions or a Cast script")?
                            .storyboard
                            .as_bytes(),
                        false,
                    )?,
                    _ => bail!("use .aiv, .txt or .json"),
                }
            } else if !json {
                print!("{}", p.source);
            }
            let mut summary = json!({
                "valid": true,
                "frames": p.movie.frames(),
                "scenes": p.movie.scenes.len(),
                "title": p.movie.title,
                "source_sha256": aiv_container::hash(p.source.as_bytes()),
            });
            if let Some(plan) = plan {
                if !json {
                    for fix in &plan.corrections {
                        eprintln!("{fix}");
                    }
                }
                summary["corrections"] = json!(plan.corrections);
                if !plan.shots.is_empty() {
                    summary["shots"] = json!(plan.shots);
                }
            }
            if json {
                println!("{summary}");
            }
        }
        Action::Init { project } => {
            fs::create_dir(&project)?;
            save(
                &project.join("video.txt"),
                include_bytes!("../../../examples/sunrise/video.txt"),
                false,
            )?;
        }
        Action::Import {
            file,
            alias,
            project,
        } => {
            aiv_language::id(&alias)?;
            let bytes = bounded(&file, 64 * MIB)?;
            let bytes = if bytes.starts_with(&[0xff, 0xd8]) {
                aiv_assets::still_image(bytes)?
            } else {
                bytes
            };
            ensure!(bytes.len() <= 64 * MIB, "image exceeds 64 MiB");
            let ext = if bytes.starts_with(b"RIFF") {
                aiv_audio::parse(&bytes)?;
                "wav"
            } else if aiv_assets::mesh::is_mesh(&bytes) {
                aiv_assets::mesh::decode(&bytes)?;
                "aivmesh"
            } else if aiv_assets::is_font(&bytes) {
                if bytes.starts_with(b"OTTO") {
                    "otf"
                } else {
                    "ttf"
                }
            } else {
                aiv_assets::validate_image(&bytes)?;
                if aiv_assets::footage::is_video(&bytes) {
                    "aivmj"
                } else if aiv_assets::cel::is_cel(&bytes) {
                    "aivcel"
                } else if aiv_assets::is_png(&bytes) {
                    "png"
                } else {
                    "svg"
                }
            };
            let root = project.canonicalize()?;
            let dir = root.join("assets");
            if let Ok(meta) = fs::symlink_metadata(&dir) {
                ensure!(!meta.file_type().is_symlink(), "external directory");
            }
            fs::create_dir_all(&dir)?;
            ensure!(dir.canonicalize()?.starts_with(&root), "external directory");

            ensure!(
                [
                    "png", "svg", "wav", "aivmj", "aivcel", "aivmesh", "ttf", "otf"
                ]
                .iter()
                .all(|other| !dir.join(format!("{alias}.{other}")).exists()),
                "asset alias already in use"
            );
            save(&dir.join(format!("{alias}.{ext}")), &bytes, false)?;
        }
        Action::Compile {
            project,
            out,
            profile,
            poster,
            provenance,
            json,
        } => {
            ensure!(profile == "core2d", "unsupported profile");
            let p = compile(&project)?;
            render(&p.movie, &p.assets, 0., p.movie.size).context("render frame")?;
            let bytes = if !poster && provenance.is_none() {
                p.encode()?
            } else {
                let mut optional = Vec::new();
                if poster {
                    optional.push(("POST", render_poster(&p)?));
                }
                if let Some(path) = provenance {
                    optional.push(("PROV", load_provenance(&path)?));
                }
                p.encode_with_options(3, &optional)?
            };
            save(&out, &bytes, true)?;
            let warnings: Vec<_> = aiv_language::parse_with_diagnostics(&p.source)
                .map(|r| r.warnings)
                .unwrap_or_default();
            if json {
                let mut payload = json!({
                    "valid": true,
                    "frames": p.movie.frames(),
                    "scenes": p.movie.scenes.len(),
                    "assets": p.assets.len(),
                    "bytes": bytes.len(),
                    "out": out,
                });
                if !warnings.is_empty() {
                    payload["warnings"] = json!(
                        warnings
                            .iter()
                            .map(aiv_language::Diagnostic::to_json)
                            .collect::<Vec<_>>()
                    );
                }
                println!("{payload}");
            }
        }
        Action::Optimize {
            file,
            preset,
            poster,
            provenance,
            out,
            force,
            json,
        } => {
            let level = match preset.as_str() {
                "fast" => 3,
                "balanced" => 9,
                "max" => 19,
                _ => bail!("unsupported preset {preset} (use fast, balanced or max)"),
            };
            ensure!(
                force || !out.exists(),
                "output exists (pass --force to overwrite)"
            );
            let input_bytes = fs::metadata(&file)?.len();
            let checked = aiv_compiler::check(&file, false)?;
            verify_media(&checked.project)?;
            let mut optional = aiv_compiler::optional_chunks(&file)?;
            if poster {
                optional.retain(|(kind, _)| kind != "POST");
                optional.push(("POST".into(), render_poster(&checked.project)?));
            }
            if let Some(path) = provenance {
                optional.retain(|(kind, _)| kind != "PROV");
                optional.push(("PROV".into(), load_provenance(&path)?));
            }
            let opt_refs: Vec<(&str, Vec<u8>)> = optional
                .iter()
                .map(|(kind, data)| (kind.as_str(), data.clone()))
                .collect();
            let bytes = checked.project.encode_with_options(level, &opt_refs)?;
            aiv_container::save_with_overwrite(&out, &bytes, true, force)?;
            let output_bytes = bytes.len() as u64;
            let saved_bytes = input_bytes as i64 - output_bytes as i64;
            let optional_kinds: Vec<&str> = optional.iter().map(|(k, _)| k.as_str()).collect();
            if json {
                println!(
                    "{}",
                    json!({
                        "preset": preset,
                        "level": level,
                        "input_bytes": input_bytes,
                        "output_bytes": output_bytes,
                        "saved_bytes": saved_bytes,
                        "optional_chunks": optional_kinds,
                        "out": out,
                    })
                );
            } else {
                println!(
                    "Optimized {} ({preset}) | {input_bytes} -> {output_bytes} bytes (saved {saved_bytes})",
                    out.display()
                );
            }
        }
        Action::Repair { file, out, json } => {
            let checked = aiv_compiler::check(&file, true)?;
            ensure!(!checked.rebuilt.is_empty(), "no repair needed");
            verify_media(&checked.project)?;
            save(&out, &checked.project.encode()?, true)?;
            if json {
                println!(
                    "{}",
                    json!({"rebuilt":checked.rebuilt,"original_compiler":checked.compiler,"compiler":env!("CARGO_PKG_VERSION"),"out":out})
                )
            } else {
                println!(
                    "Rebuilt {} in {}",
                    checked.rebuilt.join(", "),
                    out.display()
                )
            }
        }
        Action::Benchmark {
            file,
            samples,
            size,
            json,
        } => {
            use std::time::Instant;
            let size = dimensions(&size)?;
            let start = Instant::now();
            let p = open(&file)?;
            let open_ms = start.elapsed().as_secs_f64() * 1000.;
            let frames = p.movie.frames();
            let count = samples.min(frames);
            let mut times = Vec::new();
            let mut cache = aiv_render_cpu::Cache::default();
            for i in 0..count {
                let frame = i * (frames - 1) / (count - 1).max(1);
                let start = Instant::now();
                let _pixels = aiv_render_cpu::render_cached(
                    &p.movie,
                    &p.assets,
                    p.movie.tick(frame),
                    size,
                    &mut cache,
                )?;
                times.push(start.elapsed().as_secs_f64() * 1000.);
            }
            times.sort_by(f64::total_cmp);
            let n = times.len();
            let median = (times[(n - 1) / 2] + times[n / 2]) / 2.;
            let p95 = times[(n * 95).div_ceil(100) - 1];
            if json {
                println!(
                    "{}",
                    json!({"frames":frames,"samples":count,"size":size,"open_ms":open_ms,"median_ms":median,"p95_ms":p95})
                )
            } else {
                println!(
                    "{count} samples at {}x{} | open {open_ms:.2} ms | median {median:.2} ms | p95 {p95:.2} ms",
                    size[0], size[1]
                )
            }
        }
        Action::Validate { file, json, strict } => {
            let checked = aiv_compiler::check(&file, false)?;
            let p = checked.project;
            if strict {
                verify_media(&p)?;
            }
            if json {
                let mut payload = json!({
                    "valid": true,
                    "compiler": checked.compiler,
                    "required_features": checked.features,
                    "scenes": p.movie.scenes.len(),
                    "duration_ticks": p.movie.duration.to_string(),
                    "frames": p.movie.frames(),
                    "assets": p.assets.len(),
                });
                if !checked.warnings.is_empty() {
                    payload["warnings"] = json!(
                        checked
                            .warnings
                            .iter()
                            .map(aiv_language::Diagnostic::to_json)
                            .collect::<Vec<_>>()
                    );
                }
                println!("{payload}")
            } else {
                println!(
                    "Valid AIV | {} frames | {} assets",
                    p.movie.frames(),
                    p.assets.len()
                )
            }
        }
        Action::Inspect { file, view, json } => {
            if let Some(at) = view.layout {
                let p = open(&file)?;
                let ticks = aiv_language::ticks(&at)?;
                let sec = ticks as f64 / 48_000.0;
                let layout = aiv_compiler::lint::inspect_frame(&p, sec);
                if json {
                    println!("{}", serde_json::to_string_pretty(&layout)?);
                } else {
                    println!(
                        "Scene '{}' @ {:.2}s ({}x{}) | {} nodes | audio peak {:.1} dBFS",
                        layout.scene_id,
                        layout.time_sec,
                        layout.canvas[0],
                        layout.canvas[1],
                        layout.nodes.len(),
                        layout.audio.peak_dbfs
                    );
                    for n in &layout.nodes {
                        if let Some(b) = &n.bounds {
                            println!(
                                "  {:<20} {:<6} depth={:<3} op={:.2} pivot=[{:.0},{:.0}] box=[{:.0},{:.0} {:.0}x{:.0}]",
                                n.id,
                                n.kind,
                                n.depth,
                                n.opacity,
                                n.pivot_world[0],
                                n.pivot_world[1],
                                b.x,
                                b.y,
                                b.w,
                                b.h
                            );
                        }
                    }
                }
                return Ok(());
            }
            let mut doc = Document::open(file)?;
            if view.source {
                let src = String::from_utf8(doc.kind("SRCE")?)?;
                if json {
                    println!("{}", json!({"source":src}))
                } else {
                    print!("{src}")
                }
            } else if let Some(name) = view.scene {
                let ir: serde_json::Value = serde_json::from_slice(&doc.kind("IRJS")?)?;
                let scene = ir["movie"]["scenes"]
                    .as_array()
                    .context("invalid IR")?
                    .iter()
                    .find(|s| s["id"] == name)
                    .context("scene missing")?;
                println!("{scene}")
            } else if view.provenance {
                let raw = doc
                    .kind("PROV")
                    .context("no provenance chunk in container")?;
                aiv_compiler::validate_optional("PROV", &raw)?;
                println!("{}", String::from_utf8(raw)?)
            } else {
                let raw = doc.kind("MANF")?;
                let _: serde_json::Value = serde_json::from_slice(&raw)?;
                println!("{}", String::from_utf8(raw)?)
            }
        }
        Action::Edit {
            file,
            patch,
            out,
            dry_run,
        } => {
            let patch = serde_json::from_slice(&bounded(&patch, 16384)?)?;
            let p = aiv_compiler::edit(open(&file)?, patch)?;
            if dry_run {
                print!("{}", p.source)
            } else {
                let mut optional = aiv_compiler::optional_chunks(&file)?;
                let bytes = if optional.is_empty() {
                    p.encode()?
                } else {
                    if optional.iter().any(|(kind, _)| kind == "POST") {
                        let png = render_poster(&p)?;
                        for (kind, data) in &mut optional {
                            if kind == "POST" {
                                *data = png.clone();
                            }
                        }
                    }
                    let refs: Vec<(&str, Vec<u8>)> = optional
                        .iter()
                        .map(|(k, v)| (k.as_str(), v.clone()))
                        .collect();
                    p.encode_with_options(3, &refs)?
                };
                save(&out, &bytes, true)?
            }
        }
        Action::Extract {
            file,
            asset,
            poster,
            out,
        } => {
            if poster {
                let mut doc = Document::open(file)?;
                let png = doc.kind("POST").context("no poster chunk in container")?;
                aiv_compiler::validate_optional("POST", &png)?;
                save(&out, &png, false)?;
            } else {
                let asset = asset.context("expected --asset or --poster")?;
                save(
                    &out,
                    open(&file)?.assets.get(&asset).context("unknown asset")?,
                    false,
                )?;
            }
        }
        Action::Render {
            file,
            out,
            at,
            size,
            timeline_only,
        } => {
            ensure!(!out.exists(), "output exists");
            let p = open(&file)?;
            let size = if let Some(s) = size {
                dimensions(&s)?
            } else {
                p.movie.size
            };
            match out.extension().and_then(|s| s.to_str()) {
                Some("png") => {
                    let t = aiv_language::ticks(at.as_deref().unwrap_or("0s"))?;
                    save(
                        &out,
                        &render(&p.movie, &p.assets, t as f64, size)
                            .and_then(|f| Ok(f.encode_png()?))
                            .context("render PNG")?,
                        false,
                    )?
                }
                Some("wav") if at.is_none() => {
                    let parent = out
                        .parent()
                        .filter(|p| !p.as_os_str().is_empty())
                        .unwrap_or(std::path::Path::new("."));
                    let mut wav = tempfile::NamedTempFile::new_in(parent)?;
                    aiv_audio::write_wav(&p.movie, &p.assets, &mut wav).context("render WAV")?;
                    wav.as_file().sync_all()?;
                    wav.persist_noclobber(out)?;
                }
                Some("mp4") if at.is_none() => {
                    aiv_export::video(&p, size, &out, |_| Ok(())).context("render MP4")?
                }
                Some("fcpxml") if at.is_none() => {
                    let opts = aiv_export::nle::NleOptions {
                        render_media: !timeline_only,
                        size: Some(size),
                    };
                    aiv_export::nle::export_fcpxml(&p, &out, &opts).context("export FCPXML")?;
                }
                Some("otio") if at.is_none() => {
                    let opts = aiv_export::nle::NleOptions {
                        render_media: !timeline_only,
                        size: Some(size),
                    };
                    aiv_export::nle::export_otio(&p, &out, &opts).context("export OTIO")?;
                }
                _ => bail!("expected .png, .wav, .mp4, .fcpxml or .otio (use --at only for PNG)"),
            }
        }
        Action::Play { file, exit_at_end } => aiv_cli::play(Some(file), exit_at_end)?,
        Action::PackCel {
            frames,
            sheet,
            chroma_key,
            tolerance,
            fps,
            size,
            looping,
            out,
        } => {
            ensure!(!out.exists(), "output exists");
            let (a, b) = fps.split_once('/').unwrap_or((&fps, "1"));
            let rate = [a.parse()?, b.parse()?];
            let cel = if let Some(grid) = sheet {
                ensure!(
                    frames.len() == 1,
                    "--sheet expects exactly one sprite-sheet PNG file"
                );
                let [cols, rows] = dimensions(&grid)?;
                let chroma = chroma_key
                    .as_deref()
                    .map(|c| -> Result<([u8; 3], u8)> {
                        let hex = c.trim().trim_start_matches('#');
                        ensure!(
                            hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()),
                            "chroma-key must be #RRGGBB"
                        );
                        let v = u32::from_str_radix(hex, 16)?;
                        Ok(([(v >> 16) as u8, (v >> 8) as u8, v as u8], tolerance))
                    })
                    .transpose()?;
                let raw = bounded(&frames[0], 64 * MIB)?;
                aiv_assets::cel::encode_sprite_sheet(&raw, cols, rows, rate, looping, chroma, None)?
            } else {
                let mut raw = Vec::with_capacity(frames.len());
                for path in &frames {
                    raw.push(bounded(path, 64 * MIB)?);
                }
                let target_size = if let Some(s) = size {
                    dimensions(&s)?
                } else {
                    aiv_assets::image_size(&raw[0])?
                };
                let refs: Vec<&[u8]> = raw.iter().map(Vec::as_slice).collect();
                aiv_assets::cel::encode_frames_mixed(&refs, target_size, rate, looping)?
            };
            save(&out, &cel, false)?;
        }
        Action::Lint { file, json } => {
            let p = open(&file)?;
            let report = aiv_compiler::lint::lint(&p);
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else if report.issues.is_empty() {
                println!(
                    "Clean AIV | {} scenes | {:.2}s | audio peak {:.1} dBFS",
                    report.scenes, report.duration_sec, report.audio.peak_dbfs
                );
            } else {
                for iss in &report.issues {
                    println!(
                        "[{}] {} ({}{}): {} -> {}",
                        iss.severity,
                        iss.code,
                        iss.scene,
                        iss.object
                            .as_deref()
                            .map_or(String::new(), |o| format!(".{o}")),
                        iss.message,
                        iss.suggestion
                    );
                }
            }
        }
        Action::Sheet {
            file,
            out,
            samples,
            cols,
            tile_size,
            overlay,
            json,
        } => {
            ensure!(!out.exists(), "output exists");
            let p = open(&file)?;
            let tile = dimensions(&tile_size)?;
            let cs = aiv_render_cpu::sheet::render_contact_sheet(
                &p.movie,
                &p.assets,
                &aiv_render_cpu::sheet::SheetOptions {
                    samples: samples as usize,
                    cols: cols as usize,
                    tile_size: tile,
                    overlay,
                    times: Vec::new(),
                },
            )?;
            let png = cs.pixmap.encode_png()?;
            save(&out, &png, false)?;
            if json {
                let panels: Vec<_> = cs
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
                println!(
                    "{}",
                    json!({
                        "valid": true,
                        "out": out.display().to_string(),
                        "size": [cs.pixmap.width(), cs.pixmap.height()],
                        "overlay": overlay,
                        "panels": panels,
                    })
                );
            }
        }
        Action::Patch {
            file,
            patch,
            out,
            dry_run,
            force,
            json,
        } => {
            let patch_raw = bounded(&patch, 256 * 1024)?;
            let dest = out.unwrap_or_else(|| file.clone());
            if !dry_run && dest.exists() && !force {
                bail!("output exists (pass --force to overwrite)");
            }
            if file.extension().and_then(|e| e.to_str()) == Some("json") {
                let val: serde_json::Value = serde_json::from_slice(&patch_raw)?;
                let base = val
                    .get("base_sha256")
                    .and_then(|v| v.as_str())
                    .context("storyboard patch requires base_sha256")?;
                let ops: Vec<aiv_compiler::patch::JsonPatchOp> =
                    serde_json::from_value(val.get("ops").context("missing ops")?.clone())?;
                let raw = fs::read_to_string(&file)?;
                let (patched, new_hash) = aiv_compiler::patch::patch_storyboard(&raw, base, &ops)?;
                if !dry_run {
                    aiv_container::save_with_overwrite(&dest, patched.as_bytes(), false, force)?;
                }
                if json {
                    println!(
                        "{}",
                        json!({
                            "valid": true,
                            "dry_run": dry_run,
                            "base_sha256": base,
                            "new_sha256": new_hash,
                            "out": dest.display().to_string(),
                        })
                    );
                } else if dry_run {
                    print!("{patched}");
                }
                return Ok(());
            }

            let sp: aiv_compiler::patch::SemanticPatch = serde_json::from_slice(&patch_raw)?;
            let loaded = open(&file)?;
            let notes_path = aiv_compiler::notes::sidecar_path(&file);
            if notes_path.exists() {
                let book = aiv_compiler::notes::load(&notes_path)?;
                book.check_patch_locks_in_movie(&loaded.movie, &sp)?;
            }
            let mut optional = aiv_compiler::optional_chunks(&file)?;
            let (updated, outcome) = aiv_compiler::patch::apply(loaded, &sp)?;
            if !dry_run {
                let bytes = if optional.is_empty() {
                    updated.encode()?
                } else {
                    if optional.iter().any(|(kind, _)| kind == "POST") {
                        let png = render_poster(&updated)?;
                        for (kind, data) in &mut optional {
                            if kind == "POST" {
                                *data = png.clone();
                            }
                        }
                    }
                    let refs: Vec<(&str, Vec<u8>)> = optional
                        .iter()
                        .map(|(k, v)| (k.as_str(), v.clone()))
                        .collect();
                    updated.encode_with_options(3, &refs)?
                };
                aiv_container::save_with_overwrite(&dest, &bytes, true, force)?;
            }
            if json {
                println!(
                    "{}",
                    json!({
                        "valid": true,
                        "dry_run": dry_run,
                        "out": dest.display().to_string(),
                        "patch": outcome,
                    })
                );
            } else {
                print!("{}", outcome.diff);
            }
        }
        Action::Ingest { kind } => match kind {
            IngestAction::Voice {
                file,
                alias,
                out_dir,
                captions,
                speaker,
                size,
                generator,
                model,
                prompt,
                provenance_out,
                json,
            } => {
                let canvas = dimensions(&size)?;
                let out_wav = out_dir.join(format!("{alias}.wav"));
                let res = aiv_export::ingest::ingest_voice(
                    &file,
                    &out_wav,
                    &aiv_export::ingest::VoiceIngestOptions {
                        alias,
                        speaker,
                        captions,
                        generator,
                        model,
                        prompt,
                        canvas,
                    },
                )?;
                if let Some(p_out) = provenance_out {
                    fs::write(&p_out, serde_json::to_vec_pretty(&res["provenance"])?)?;
                }
                if json {
                    println!("{}", serde_json::to_string_pretty(&res)?);
                } else {
                    println!(
                        "Ingested voice '{}' -> {} ({:.2}s, {} captions)",
                        res["alias"].as_str().unwrap_or(""),
                        res["out"].as_str().unwrap_or(""),
                        res["duration_sec"].as_f64().unwrap_or(0.0),
                        res["captions_count"].as_u64().unwrap_or(0),
                    );
                }
            }
            IngestAction::Sheet {
                file,
                alias,
                grid,
                out_dir,
                auto_key,
                chroma_key,
                tolerance,
                fps,
                looping,
                frames,
                generator,
                model,
                prompt,
                provenance_out,
                json,
            } => {
                let [cols, rows] = dimensions(&grid)?;
                let (a, b) = fps.split_once('/').unwrap_or((&fps, "1"));
                let rate = [a.parse()?, b.parse()?];
                let chroma = chroma_key
                    .as_deref()
                    .map(|c| -> Result<[u8; 3]> {
                        let hex = c.trim().trim_start_matches('#');
                        ensure!(
                            hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()),
                            "chroma-key must be #RRGGBB"
                        );
                        let v = u32::from_str_radix(hex, 16)?;
                        Ok([(v >> 16) as u8, (v >> 8) as u8, v as u8])
                    })
                    .transpose()?;
                let out_cel = out_dir.join(format!("{alias}.aivcel"));
                let res = aiv_export::ingest::ingest_sheet(
                    &file,
                    &out_cel,
                    &aiv_export::ingest::SheetIngestOptions {
                        alias,
                        cols,
                        rows,
                        fps: rate,
                        looping,
                        chroma_key: chroma,
                        auto_key,
                        tolerance,
                        frame_limit: frames,
                        generator,
                        model,
                        prompt,
                    },
                )?;
                if let Some(p_out) = provenance_out {
                    fs::write(&p_out, serde_json::to_vec_pretty(&res["provenance"])?)?;
                }
                if json {
                    println!("{}", serde_json::to_string_pretty(&res)?);
                } else {
                    println!(
                        "Ingested cel '{}' -> {} ({} frames)",
                        res["alias"].as_str().unwrap_or(""),
                        res["out"].as_str().unwrap_or(""),
                        res["frames"].as_u64().unwrap_or(0),
                    );
                }
            }
            IngestAction::Provenance {
                files,
                out,
                generator,
                model,
                prompt,
                json,
            } => {
                let doc = aiv_export::ingest::build_provenance_manifest(
                    &files,
                    generator.as_deref(),
                    model.as_deref(),
                    prompt.as_deref(),
                )?;
                fs::write(&out, serde_json::to_vec_pretty(&doc)?)?;
                if json {
                    println!("{}", serde_json::to_string_pretty(&doc)?);
                } else {
                    println!("Wrote provenance manifest -> {}", out.display());
                }
            }
        },
        Action::Skill { print, install } => {
            const SKILL_MD: &str = include_str!("../../../skills/omega-aiv/SKILL.md");
            const RECIPES_MD: &str =
                include_str!("../../../skills/omega-aiv/references/cinema-recipes.md");
            const MCP_NLE_MD: &str =
                include_str!("../../../skills/omega-aiv/references/mcp-and-nle.md");
            if print {
                print!("{SKILL_MD}");
            } else if let Some(dir) = install {
                let target = dir.join("omega-aiv");
                let refs = target.join("references");
                fs::create_dir_all(&refs)?;
                fs::write(target.join("SKILL.md"), SKILL_MD)?;
                fs::write(refs.join("cinema-recipes.md"), RECIPES_MD)?;
                fs::write(refs.join("mcp-and-nle.md"), MCP_NLE_MD)?;
                println!("Installed omega-aiv Agent Skill -> {}", target.display());
            }
        }
        Action::Library { kind } => match kind {
            LibraryAction::Extract {
                file,
                out,
                name,
                libraries,
                assets,
                force,
                json,
            } => {
                let doc = if file.extension().and_then(|e| e.to_str()) == Some("aiv") {
                    let project = open(&file)?;
                    aiv_compiler::story::library::extract_from_project(&project, name.as_deref())?
                } else {
                    let raw = bounded(&file, aiv_compiler::story::library::MAX_LIBRARY_BYTES)?;
                    let text = std::str::from_utf8(&raw).context("input JSON must be UTF-8")?;
                    let loaded_libs = load_extra_libraries(&libraries)?;
                    let extra_refs: Vec<(&str, &str)> = loaded_libs
                        .iter()
                        .map(|(k, v)| (k.as_str(), v.as_str()))
                        .collect();
                    let mut lib_dirs = Vec::new();
                    if let Some(dir) = &assets {
                        lib_dirs.push(dir.clone());
                    }
                    if let Some(parent) = file.parent()
                        && !parent.as_os_str().is_empty()
                    {
                        lib_dirs.push(parent.to_path_buf());
                    } else {
                        lib_dirs.push(PathBuf::from("."));
                    }
                    aiv_compiler::story::library::extract_from_story(
                        text,
                        &extra_refs,
                        |lib_name| load_confined_library(lib_name, &lib_dirs),
                        name.as_deref(),
                    )?
                };
                let pretty = serde_json::to_string_pretty(&doc)?;
                aiv_container::save_with_overwrite(&out, pretty.as_bytes(), false, force)?;
                let summary = aiv_compiler::story::library::inspect(&pretty)?;
                if json {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&json!({
                            "ok": true,
                            "out": out.display().to_string(),
                            "bytes": pretty.len(),
                            "summary": summary,
                        }))?
                    );
                } else {
                    println!(
                        "Extracted Show Bible '{}' -> {} ({} bytes)",
                        summary["name"].as_str().unwrap_or("Show Bible"),
                        out.display(),
                        pretty.len()
                    );
                }
            }
            LibraryAction::Inspect { file, json } => {
                let raw = bounded(&file, aiv_compiler::story::library::MAX_LIBRARY_BYTES)?;
                let text = std::str::from_utf8(&raw).context("library JSON must be UTF-8")?;
                let summary = aiv_compiler::story::library::inspect(text)?;
                if json {
                    println!("{}", serde_json::to_string_pretty(&summary)?);
                } else {
                    println!(
                        "Show Bible: {}",
                        summary["name"].as_str().unwrap_or("Unnamed")
                    );
                    if let Some(desc) = summary["description"].as_str()
                        && !desc.is_empty()
                    {
                        println!("  {desc}");
                    }
                    if let Some(counts) = summary["counts"].as_object() {
                        for (k, v) in counts {
                            println!("  {k}: {}", v.as_u64().unwrap_or(0));
                        }
                    }
                    if let Some(comps) = summary["catalog"]["components"].as_array() {
                        for c in comps {
                            let id = c["id"].as_str().unwrap_or("");
                            let parts: Vec<&str> = c["parts"]
                                .as_array()
                                .map(|a| a.iter().filter_map(|p| p.as_str()).collect())
                                .unwrap_or_default();
                            println!("  component {id} -> parts: [{}]", parts.join(", "));
                        }
                    }
                }
            }
        },
        Action::Mcp { root } => mcp::serve(root)?,
        Action::Gen { kind } => match kind {
            GenAction::Sfx {
                preset,
                duration,
                pitch,
                seed,
                out,
                force,
                json,
            } => {
                let wav = aiv_audio::synth::render_sfx(&preset, duration, pitch, seed)?;
                let parsed = aiv_audio::parse(&wav)?;
                let dur = parsed.frames() as f64 / f64::from(aiv_audio::synth::SAMPLE_RATE);
                aiv_container::save_with_overwrite(&out, &wav, false, force)?;
                if json {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&json!({
                            "ok": true,
                            "kind": "sfx",
                            "preset": preset,
                            "duration_sec": (dur * 1000.0).round() / 1000.0,
                            "bytes": wav.len(),
                            "out": out.display().to_string(),
                        }))?
                    );
                } else {
                    println!(
                        "Generated SFX '{preset}' ({:.2}s, {} bytes) -> {}",
                        dur,
                        wav.len(),
                        out.display()
                    );
                }
            }
            GenAction::Music {
                mood,
                bpm,
                duration,
                seed,
                out,
                force,
                json,
            } => {
                let wav = aiv_audio::synth::render_music(&mood, bpm, duration, seed)?;
                let parsed = aiv_audio::parse(&wav)?;
                let dur = parsed.frames() as f64 / f64::from(aiv_audio::synth::SAMPLE_RATE);
                aiv_container::save_with_overwrite(&out, &wav, false, force)?;
                if json {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&json!({
                            "ok": true,
                            "kind": "music",
                            "mood": mood,
                            "bpm": bpm,
                            "duration_sec": (dur * 1000.0).round() / 1000.0,
                            "bytes": wav.len(),
                            "out": out.display().to_string(),
                        }))?
                    );
                } else {
                    println!(
                        "Generated Music '{mood}' @ {bpm:.0} BPM ({:.2}s, {} bytes) -> {}",
                        dur,
                        wav.len(),
                        out.display()
                    );
                }
            }
            GenAction::Tts {
                text,
                voice,
                rate,
                engine,
                out,
                force,
                json,
            } => {
                let res = aiv_audio::tts::synthesize(&text, &voice, &engine, rate)?;
                aiv_container::save_with_overwrite(&out, &res.wav, false, force)?;
                if json {
                    let visemes: Vec<serde_json::Value> = res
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
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&json!({
                            "ok": true,
                            "kind": "tts",
                            "engine": res.engine_used,
                            "voice": voice,
                            "duration_sec": (res.duration_sec * 1000.0).round() / 1000.0,
                            "bytes": res.wav.len(),
                            "visemes": visemes,
                            "out": out.display().to_string(),
                        }))?
                    );
                } else {
                    println!(
                        "Generated TTS ({}, {:.2}s, {} visemes, {} bytes) -> {}",
                        res.engine_used,
                        res.duration_sec,
                        res.visemes.len(),
                        res.wav.len(),
                        out.display()
                    );
                }
            }
            GenAction::Mesh {
                preset,
                obj,
                color,
                accent,
                outline,
                out,
                force,
                json,
            } => {
                let primary_rgb = color.as_deref().map(parse_hex_rgb).transpose()?;
                let accent_rgb = accent.as_deref().map(parse_hex_rgb).transpose()?;
                let mesh = if let Some(obj_path) = obj {
                    let raw = bounded(&obj_path, 16 * MIB)?;
                    let text = std::str::from_utf8(&raw).context("OBJ file must be UTF-8")?;
                    let mat = aiv_assets::mesh::material_from_rgb(
                        primary_rgb.unwrap_or([215, 200, 178]),
                        outline,
                        false,
                    );
                    aiv_assets::mesh::parse_obj(text, mat)?
                } else {
                    let name = preset.as_deref().unwrap_or("pirate-ship");
                    aiv_assets::mesh::preset(name, primary_rgb, accent_rgb)?
                };
                let bytes = aiv_assets::mesh::encode(&mesh)?;
                let info = aiv_assets::mesh::inspect(&bytes)?;
                aiv_container::save_with_overwrite(&out, &bytes, false, force)?;
                if json {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&json!({
                            "ok": true,
                            "kind": "mesh",
                            "vertices": info.vertices,
                            "triangles": info.triangles,
                            "materials": info.materials,
                            "bytes": bytes.len(),
                            "out": out.display().to_string(),
                        }))?
                    );
                } else {
                    println!(
                        "Generated 3D .aivmesh ({} verts, {} tris, {} mats, {} bytes) -> {}",
                        info.vertices,
                        info.triangles,
                        info.materials,
                        bytes.len(),
                        out.display()
                    );
                }
            }
        },
    }
    Ok(())
}
fn exit_code(e: &anyhow::Error, msg: &str) -> i32 {
    if e.chain().any(|cause| cause.is::<std::io::Error>()) && !msg.starts_with("render") {
        return 5;
    }
    if msg.contains("budget exceeded")
        || msg.contains("exceed budget")
        || msg.contains("exceeds 64 MiB")
        || msg.contains("exceeds 128 MiB")
    {
        7
    } else if msg.contains("unsupported") {
        4
    } else if msg.starts_with("render") {
        6
    } else if msg.contains("AIV-E021") {
        3
    } else if msg.contains("AIV-E001") {
        2
    } else {
        3
    }
}
fn main() {
    let cli = Cli::parse();
    let machine = matches!(
        cli.action,
        Action::Story { json: true, .. }
            | Action::Compile { json: true, .. }
            | Action::Validate { json: true, .. }
            | Action::Repair { json: true, .. }
            | Action::Optimize { json: true, .. }
            | Action::Benchmark { json: true, .. }
            | Action::Inspect { json: true, .. }
            | Action::Lint { json: true, .. }
            | Action::Sheet { json: true, .. }
            | Action::Patch { json: true, .. }
            | Action::Library {
                kind: LibraryAction::Extract { json: true, .. }
                    | LibraryAction::Inspect { json: true, .. }
            }
            | Action::Ingest {
                kind: IngestAction::Voice { json: true, .. }
                    | IngestAction::Sheet { json: true, .. }
                    | IngestAction::Provenance { json: true, .. }
            }
            | Action::Gen {
                kind: GenAction::Sfx { json: true, .. }
                    | GenAction::Music { json: true, .. }
                    | GenAction::Tts { json: true, .. }
                    | GenAction::Mesh { json: true, .. }
            }
    );
    if let Err(e) = run(cli.action) {
        let msg = format!("{e:#}");
        let code = exit_code(&e, &msg);
        if machine {
            let mut payload = json!({"valid":false,"error":msg,"exit_code":code});
            if let Some(diag) = e
                .chain()
                .find_map(|cause| cause.downcast_ref::<aiv_language::Diagnostic>())
            {
                payload["diagnostic"] = diag.to_json();
            }
            println!("{payload}")
        } else {
            eprintln!("{msg}")
        }
        std::process::exit(code)
    }
}
