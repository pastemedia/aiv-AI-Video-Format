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
        /// Print copyable instructions for a text model.
        #[arg(long,conflicts_with_all=["file","schema","example","out","json"])]
        prompt: bool,
        /// Print the storyboard JSON Schema.
        #[arg(long,conflicts_with_all=["file","example","out","json"])]
        schema: bool,
        /// Print a complete example storyboard.
        #[arg(long,conflicts_with_all=["file","out","json"])]
        example: bool,
        /// Write .aiv, editable .txt or expanded .json for directions and Cast scripts.
        #[arg(long)]
        out: Option<PathBuf>,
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
        #[arg(long)]
        asset: String,
        #[arg(long)]
        out: PathBuf,
    },
}
fn verify_media(p: &aiv_compiler::Project) -> Result<()> {
    for (name, b) in &p.assets {
        if aiv_assets::footage::is_video(b) {
            let (_, duration) = aiv_assets::footage::inspect(b)?;
            for tick in (0..duration).step_by(1600) {
                aiv_assets::footage::frame(b, tick)
                    .with_context(|| format!("Decode {name} at tick {tick}"))?;
            }
        }
    }

    Ok(())
}
fn dimensions(s: &str) -> Result<[u32; 2]> {
    let (a, b) = s.split_once('x').context("expected WxH")?;
    Ok([a.parse()?, b.parse()?])
}
fn run(action: Action) -> Result<()> {
    match action {
        Action::Story {
            file,
            assets,
            prompt,
            schema,
            example,
            out,
            json,
        } => {
            use aiv_compiler::story;
            use std::io::Read;
            if prompt || schema || example {
                print!(
                    "{}",
                    if prompt {
                        story::PROMPT
                    } else if schema {
                        story::SCHEMA
                    } else {
                        story::SAMPLE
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
            let (p, plan) = story::compile_with_plan(std::str::from_utf8(&data)?, |name| {
                let dir = assets
                    .as_ref()
                    .context("attach files using --assets DIRECTORY")?
                    .canonicalize()?;
                let mut found = [
                    "png", "jpg", "jpeg", "svg", "wav", "aivmj", "mp4", "mov", "webm", "mkv",
                ]
                .into_iter()
                .map(|ext| dir.join(format!("{name}.{ext}")))
                .filter(|p| p.is_file());
                let path = found
                    .next()
                    .context("expected a named local image, video or WAV")?
                    .canonicalize()?;
                ensure!(found.next().is_none(), "ambiguous image alias");
                ensure!(path.starts_with(&dir), "image outside selected directory");
                aiv_export::import::story_asset(bounded(&path, 64 * MIB)?)
            })?;
            if let Some(dest) = out {
                match dest.extension().and_then(|x| x.to_str()) {
                    Some("aiv") => save(&dest, &p.encode()?, true)?,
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
            let mut summary = json!({"valid":true,"frames":p.movie.frames(),"scenes":p.movie.scenes.len(),"title":p.movie.title});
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
            } else {
                aiv_assets::validate_image(&bytes)?;
                if aiv_assets::footage::is_video(&bytes) {
                    "aivmj"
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
                ["png", "svg", "wav", "aivmj"]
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
        } => {
            ensure!(profile == "core2d", "unsupported profile");
            let p = compile(&project)?;
            render(&p.movie, &p.assets, 0., p.movie.size).context("render frame")?;
            save(&out, &p.encode()?, true)?;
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
            for i in 0..count {
                let frame = i * (frames - 1) / (count - 1).max(1);
                let start = Instant::now();
                let _pixels = render(&p.movie, &p.assets, p.movie.tick(frame), size)?;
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
                println!(
                    "{}",
                    json!({"valid":true,"compiler":checked.compiler,"required_features":checked.features,"scenes":p.movie.scenes.len(),"duration_ticks":p.movie.duration.to_string(),"frames":p.movie.frames(),"assets":p.assets.len()})
                )
            } else {
                println!(
                    "Valid AIV | {} frames | {} assets",
                    p.movie.frames(),
                    p.assets.len()
                )
            }
        }
        Action::Inspect { file, view, json } => {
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
                save(&out, &p.encode()?, true)?
            }
        }
        Action::Extract { file, asset, out } => save(
            &out,
            open(&file)?.assets.get(&asset).context("unknown asset")?,
            false,
        )?,
        Action::Render {
            file,
            out,
            at,
            size,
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
                _ => bail!("expected .png, .wav or .mp4 (use --at only for PNG)"),
            }
        }
        Action::Play { file, exit_at_end } => aiv_cli::play(Some(file), exit_at_end)?,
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
            | Action::Validate { json: true, .. }
            | Action::Repair { json: true, .. }
            | Action::Benchmark { json: true, .. }
            | Action::Inspect { json: true, .. }
    );
    if let Err(e) = run(cli.action) {
        let msg = format!("{e:#}");
        let code = exit_code(&e, &msg);
        if machine {
            println!("{}", json!({"valid":false,"error":msg,"exit_code":code}))
        } else {
            eprintln!("{msg}")
        }
        std::process::exit(code)
    }
}
