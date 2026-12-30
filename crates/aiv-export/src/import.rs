use aiv_assets::footage;
use anyhow::{Context, Result, bail, ensure};
use serde_json::Value;
use std::{
    fs,
    process::{Command, Stdio},
    time::{Duration, Instant},
};
fn run(mut cmd: Command, name: &str) -> Result<()> {
    let mut child = cmd
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .with_context(|| format!("Install FFmpeg and ffprobe for video import ({name})"))?;
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            ensure!(status.success(), "Cannot convert this clip with {name}");
            return Ok(());
        }
        if start.elapsed() > Duration::from_secs(90) {
            let _ = child.kill();
            let _ = child.wait();
            bail!("Video conversion timed out")
        }
        std::thread::sleep(Duration::from_millis(30));
    }
}
/// Storyboard video is visual only. Avoid decoding an unused audio track.
pub fn story_asset(bytes: Vec<u8>) -> Result<Vec<u8>> {
    if bytes.get(4..8) == Some(b"ftyp") || bytes.starts_with(&[26, 69, 223, 163]) {
        return Ok(transcode(&bytes, false)?.0);
    }
    Ok(bytes)
}
pub fn convert(bytes: &[u8]) -> Result<(Vec<u8>, Option<Vec<u8>>)> {
    transcode(bytes, true)
}
fn transcode(bytes: &[u8], with_audio: bool) -> Result<(Vec<u8>, Option<Vec<u8>>)> {
    let dir = tempfile::tempdir()?;
    let path = dir.path();
    let input = path.join("input");
    fs::write(&input, bytes)?;
    let kind = if bytes.starts_with(&[26, 69, 223, 163]) {
        "matroska"
    } else {
        "mov"
    };
    let opts = ["-v", "error", "-protocol_whitelist", "file", "-f", kind];
    let mut probe = Command::new("ffprobe");
    probe
        .args(opts)
        .args([
            "-show_entries",
            "stream=codec_type,width,height:format=duration",
            "-of",
            "json",
        ])
        .arg(&input)
        .stdout(fs::File::create(path.join("probe"))?);
    run(probe, "ffprobe")?;
    let info: Value = serde_json::from_slice(&fs::read(path.join("probe"))?)?;
    let streams = info["streams"].as_array().context("missing streams")?;
    let v = streams
        .iter()
        .find(|s| s["codec_type"] == "video")
        .context("missing video")?;
    ensure!(
        v["width"].as_u64().unwrap_or(0) <= 4096 && v["height"].as_u64().unwrap_or(0) <= 4096,
        "Video dimensions exceed 4096"
    );
    if let Some(duration) = info["format"]["duration"].as_str() {
        ensure!(
            duration.parse::<f64>()? <= 30.,
            "Use a clip up to 30 seconds"
        );
    }
    let sound = with_audio && streams.iter().any(|s| s["codec_type"] == "audio");
    let mut cmd = Command::new("ffmpeg");
    cmd.args(opts).arg("-i").arg(&input)
       .args(["-map", "0:v:0", "-frames:v", "901"])
       .arg("-vf").arg("fps=30,scale=w=min(1280\\,iw):h=min(720\\,ih):force_original_aspect_ratio=decrease:force_divisible_by=2")
       .args(["-c:v","mjpeg","-threads","2","-q:v","4","-pix_fmt","yuvj420p"]).arg(path.join("%05d.jpg"));
    if sound {
        cmd.args([
            "-map",
            "0:a:0",
            "-t",
            "30",
            "-af",
            "aresample=48000:async=1:first_pts=0",
            "-ac",
            "2",
            "-ar",
            "48000",
            "-c:a",
            "pcm_s16le",
        ])
        .arg(path.join("audio.wav"));
    }
    run(cmd, "ffmpeg")?;
    let mut frames = vec![];
    let mut total = 0;
    for n in 1..=901 {
        let f = path.join(format!("{n:05}.jpg"));
        if !f.exists() {
            break;
        }
        let b = fs::read(f)?;
        total += b.len();
        ensure!(total <= footage::LIMIT, "Converted video exceeds 64 MiB");
        frames.push(b);
    }
    Ok((
        footage::encode(frames)?,
        if sound {
            Some(fs::read(path.join("audio.wav"))?)
        } else {
            None
        },
    ))
}
