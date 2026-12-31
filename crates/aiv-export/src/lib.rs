//! Shared offline encoder. Publish only after the renderer and FFmpeg succeed.
pub mod import;
pub mod ingest;
pub mod nle;
use aiv_compiler::Project;
use anyhow::{Context, Result, ensure};
use std::{
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

pub fn video(
    p: &Project,
    size: [u32; 2],
    out: &Path,
    progress: impl Fn(u64) -> Result<()>,
) -> Result<()> {
    progress(0)?;
    let [w, h] = size;
    let [a, b] = p.movie.fps;
    ensure!(
        w > 0 && h > 0 && w <= 8192 && h <= 8192 && w * h <= 16_777_216,
        "canvas budget exceeded"
    );
    ensure!(w % 2 == 0 && h % 2 == 0, "MP4 requires even dimensions");
    let parent = out
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let temp = tempfile::Builder::new()
        .suffix(".mp4")
        .tempfile_in(parent)?;
    let temp_arg = if temp.path().to_string_lossy().starts_with('-') {
        Path::new(".").join(temp.path())
    } else {
        temp.path().to_path_buf()
    };
    let mut ffmpeg = Command::new("ffmpeg");
    ffmpeg.args([
        "-v",
        "error",
        "-nostdin",
        "-protocol_whitelist",
        "file,pipe",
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
        .arg(&temp_arg)
        .stdin(Stdio::piped())
        .spawn()
        .context("Install FFmpeg with libx264 on PATH to export MP4")?;
    let result = (|| -> Result<()> {
        let mut pipe = proc.stdin.take().context("encoder stdin")?;
        let mut cache = aiv_render_cpu::Cache::default();
        for i in 0..p.movie.frames() {
            progress(i)?;
            pipe.write_all(
                aiv_render_cpu::render_cached(
                    &p.movie,
                    &p.assets,
                    p.movie.tick(i),
                    size,
                    &mut cache,
                )?
                .data(),
            )?;
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = proc.kill();
    }
    let status = proc.wait()?;
    drop(soundtrack);
    result?;
    ensure!(status.success(), "ffmpeg failed");
    progress(p.movie.frames())?;
    temp.as_file().sync_all()?;
    temp.persist_noclobber(out)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn failed_exports_do_not_touch_destination() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/output/orbit.aiv");
        let project = aiv_compiler::open(&path).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("video.mp4");
        std::fs::write(&dest, b"original").unwrap();
        assert!(video(&project, [16, 16], &dest, |_| anyhow::bail!("Cancelled")).is_err());
        assert!(video(&project, [15, 16], &dest, |_| Ok(())).is_err());
        assert_eq!(std::fs::read(dest).unwrap(), b"original");
        assert_eq!(dir.path().read_dir().unwrap().count(), 1);
    }
}
