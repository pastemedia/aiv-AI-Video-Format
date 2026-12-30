use aiv_compiler::{Project, bounded, compile, open};
use aiv_container::{Document, MIB, save};
use aiv_render_cpu::render;
use anyhow::{Context, Result, bail, ensure};
use clap::{Args, Parser, Subcommand};
use serde_json::json;
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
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
    /// Pre-render a seekable temporary preview and open FFplay.
    Play {
        file: PathBuf,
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
fn video(p: &Project, size: [u32; 2], out: &Path) -> Result<()> {
    let [w, h] = size;
    let [a, b] = p.movie.fps;
    ensure!(w % 2 == 0 && h % 2 == 0, "MP4 requires even dimensions");
    let temp = tempfile::Builder::new()
        .suffix(".mp4")
        .tempfile_in(out.parent().context("output directory")?)?;
    let mut ffmpeg = Command::new("ffmpeg");
    ffmpeg.args([
        "-v",
        "error",
        "-nostdin",
        "-y",
        "-f",
        "rawvideo",
        "-pix_fmt",
        "rgba",
        "-s",
        &format!("{w}x{h}"),
        "-r",
        &format!("{a}/{b}"),
        "-i",
        "pipe:0",
    ]);
    let mut soundtrack = None;
    if aiv_audio::has_audio(&p.movie) {
        let mut audio = tempfile::Builder::new().suffix(".wav").tempfile()?;
        aiv_audio::write_wav(&p.movie, &p.assets, &mut audio)?;
        audio.flush()?;
        ffmpeg.args(["-f", "wav", "-i"]).arg(audio.path()).args([
            "-map", "0:v:0", "-map", "1:a:0", "-c:a", "aac", "-b:a", "192k",
        ]);
        soundtrack = Some(audio);
    } else {
        ffmpeg.arg("-an");
    }
    let mut proc = ffmpeg
        .args([
            "-c:v",
            "libx264",
            "-preset",
            "veryfast",
            "-crf",
            "18",
            "-pix_fmt",
            "yuv420p",
            "-movflags",
            "+faststart",
        ])
        .arg(temp.path())
        .stdin(Stdio::piped())
        .spawn()
        .context("launch ffmpeg")?;
    let result = (|| -> Result<()> {
        let mut pipe = proc.stdin.take().context("encoder stdin")?;
        for i in 0..p.movie.frames() {
            pipe.write_all(render(&p.movie, &p.assets, p.movie.tick(i), size)?.data())?;
        }
        Ok(())
    })();
    let status = proc.wait()?;
    drop(soundtrack);
    result?;
    ensure!(status.success(), "ffmpeg failed");
    temp.as_file().sync_all()?;
    temp.persist_noclobber(out)?;
    Ok(())
}
fn run(action: Action) -> Result<()> {
    match action {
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
            let ext = if bytes.starts_with(b"RIFF") {
                aiv_audio::parse(&bytes)?;
                "wav"
            } else {
                aiv_assets::image_size(&bytes)?;
                "png"
            };
            let dir = project.join("assets");
            fs::create_dir_all(&dir)?;
            ensure!(
                dir.canonicalize()?.starts_with(project.canonicalize()?),
                "external directory"
            );
            let other = if ext == "wav" { "png" } else { "wav" };
            ensure!(
                !dir.join(format!("{alias}.{other}")).exists(),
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
            render(&p.movie, &p.assets, 0., p.movie.size)?;
            save(&out, &p.encode()?, true)?;
        }
        Action::Validate { file, json, .. } => {
            let p = open(&file)?;
            if json {
                println!(
                    "{}",
                    json!({"valid":true,"frames":p.movie.frames(),"assets":p.assets.len()})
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
                println!("{}", String::from_utf8(doc.kind("MANF")?)?)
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
                let (a, b) = s.split_once('x').context("expected WxH")?;
                [a.parse()?, b.parse()?]
            } else {
                p.movie.size
            };
            match out.extension().and_then(|s| s.to_str()) {
                Some("png") => {
                    let t = aiv_language::ticks(at.as_deref().unwrap_or("0s"))?;
                    save(
                        &out,
                        &render(&p.movie, &p.assets, t as f64, size)?.encode_png()?,
                        false,
                    )?
                }
                Some("wav") if at.is_none() => {
                    let mut wav =
                        tempfile::NamedTempFile::new_in(out.parent().context("output directory")?)?;
                    aiv_audio::write_wav(&p.movie, &p.assets, &mut wav)?;
                    wav.as_file().sync_all()?;
                    wav.persist_noclobber(out)?;
                }
                Some("mp4") if at.is_none() => video(&p, size, &out).context("render MP4")?,
                _ => bail!("expected .png, .wav or .mp4 (use --at only for PNG)"),
            }
        }
        Action::Play { file } => {
            let p = open(&file)?;
            let temp = tempfile::tempdir()?;
            let out = temp.path().join("preview.mp4");
            video(&p, p.movie.size, &out).context("render preview")?;
            ensure!(
                Command::new("ffplay")
                    .args(["-autoexit", "-loglevel", "error"])
                    .arg(out)
                    .status()?
                    .success(),
                "ffplay failed"
            );
        }
    }
    Ok(())
}
fn main() {
    let cli = Cli::parse();
    let machine = matches!(
        cli.action,
        Action::Validate { json: true, .. } | Action::Inspect { json: true, .. }
    );
    if let Err(e) = run(cli.action) {
        let msg = format!("{e:#}");
        let code = if msg.contains("budget exceeded") {
            7
        } else if msg.contains("unsupported") {
            4
        } else if msg.starts_with("render") {
            6
        } else if e.is::<std::io::Error>() {
            5
        } else if msg.contains("AIV-E001") {
            2
        } else {
            3
        };
        if machine {
            println!("{}", json!({"valid":false,"error":msg,"exit_code":code}))
        } else {
            eprintln!("{msg}")
        }
        std::process::exit(code)
    }
}
