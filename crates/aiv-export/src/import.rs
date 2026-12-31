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
        .stderr(Stdio::piped())
        .spawn()
        .with_context(|| format!("Install FFmpeg and ffprobe for video import ({name})"))?;
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            if !status.success() {
                use std::io::Read;
                let mut err = String::new();
                if let Some(stderr) = child.stderr.take() {
                    let _ = stderr.take(4096).read_to_string(&mut err);
                }
                let detail = err.trim();
                if detail.is_empty() {
                    bail!("Cannot convert this clip with {name}");
                } else {
                    bail!("Cannot convert this clip with {name}: {detail}");
                }
            }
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
    let is_video = matches!(
        bytes.get(4..8),
        Some(b"ftyp" | b"moov" | b"mdat" | b"wide" | b"free")
    ) || bytes.starts_with(&[26, 69, 223, 163]);
    if is_video {
        return Ok(transcode(&bytes, false)?.0);
    }
    Ok(bytes)
}
pub fn convert(bytes: &[u8]) -> Result<(Vec<u8>, Option<Vec<u8>>)> {
    transcode(bytes, true)
}
fn read_bounded(path: &std::path::Path, max: usize) -> Result<Vec<u8>> {
    use std::io::Read;
    let mut buf = Vec::new();
    fs::File::open(path)?
        .take(max as u64 + 1)
        .read_to_end(&mut buf)?;
    ensure!(buf.len() <= max, "import budget exceeded");
    Ok(buf)
}
fn transcode(bytes: &[u8], with_audio: bool) -> Result<(Vec<u8>, Option<Vec<u8>>)> {
    ensure!(
        !bytes.is_empty() && bytes.len() <= 128 * 1024 * 1024,
        "Video exceeds 128 MiB"
    );
    let matroska = bytes.starts_with(&[26, 69, 223, 163]);
    let mp4 = matches!(
        bytes.get(4..8),
        Some(b"ftyp" | b"moov" | b"mdat" | b"wide" | b"free")
    );
    ensure!(matroska || mp4, "expected MP4, MOV, WebM or MKV video");
    let dir = tempfile::tempdir()?;
    let path = dir.path();
    let input = path.join("input");
    fs::write(&input, bytes)?;
    let kind = if matroska { "matroska" } else { "mov" };
    let mut opts = vec!["-v", "error", "-protocol_whitelist", "file"];
    if !matroska {
        opts.extend(["-enable_drefs", "0"]);
    }
    opts.extend(["-f", kind]);
    let mut probe = Command::new("ffprobe");
    probe
        .args(&opts)
        .args([
            "-show_entries",
            "stream=codec_type,width,height,duration:format=duration",
            "-of",
            "json",
        ])
        .arg(&input)
        .stdout(fs::File::create(path.join("probe"))?);
    run(probe, "ffprobe")?;
    let info: Value = serde_json::from_slice(&read_bounded(&path.join("probe"), 1024 * 1024)?)?;
    let streams = info["streams"].as_array().context("missing streams")?;
    let v = streams
        .iter()
        .find(|s| s["codec_type"] == "video")
        .context("missing video")?;
    let (w, h) = (
        v["width"].as_u64().context("missing video width")?,
        v["height"].as_u64().context("missing video height")?,
    );
    ensure!(
        (1..=4096).contains(&w) && (1..=4096).contains(&h),
        "Video dimensions exceed 4096"
    );
    if let Some(duration) = info["format"]["duration"]
        .as_str()
        .or_else(|| v["duration"].as_str())
    {
        let secs: f64 = duration.parse()?;
        ensure!(
            secs.is_finite() && secs > 0. && secs <= 30.,
            "Use a clip up to 30 seconds"
        );
    }
    let sound = with_audio && streams.iter().any(|s| s["codec_type"] == "audio");
    let mut cmd = Command::new("ffmpeg");
    cmd.args(&opts).arg("-i").arg(&input)
       .args(["-map", "0:v:0", "-frames:v", "900"])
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
    for n in 1..=900 {
        let f = path.join(format!("{n:05}.jpg"));
        if !f.exists() {
            break;
        }
        let b = read_bounded(&f, footage::LIMIT)?;
        total += b.len();
        ensure!(total <= footage::LIMIT, "Converted video exceeds 64 MiB");
        frames.push(b);
    }
    let audio = if sound {
        let wav = read_bounded(&path.join("audio.wav"), footage::LIMIT)?;
        aiv_audio::parse(&wav)?;
        Some(wav)
    } else {
        None
    };
    Ok((footage::encode(frames)?, audio))
}
