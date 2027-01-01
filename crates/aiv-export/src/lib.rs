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
            "-vf",
            "scale=out_color_matrix=bt709",
            "-c:v",
            "libx264",
            "-preset",
            "veryfast",
            "-crf",
            "18",
            "-pix_fmt",
            "yuv420p",
            "-colorspace",
            "bt709",
            "-color_primaries",
            "bt709",
            "-color_trc",
            "bt709",
            "-movflags",
            "+faststart",
        ])
        .arg(&temp_arg)
        .stdin(Stdio::piped())
        .spawn()
        .context("Install FFmpeg with libx264 on PATH to export MP4")?;
    let total_frames = p.movie.frames();
    let result = (|| -> Result<()> {
        let mut pipe = proc.stdin.take().context("encoder stdin")?;
        let workers = std::thread::available_parallelism()
            .map_or(1, |n| n.get())
            .min(total_frames.max(1) as usize);
        if workers <= 1 || total_frames <= 2 {
            let mut cache = aiv_render_cpu::Cache::default();
            for i in 0..total_frames {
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
            return Ok(());
        }

        use std::collections::BTreeMap;
        use std::sync::{
            atomic::{AtomicBool, AtomicU64, Ordering},
            mpsc,
        };

        let frame_bytes = (w as usize)
            .saturating_mul(h as usize)
            .saturating_mul(4)
            .max(1);
        let max_inflight = (128 * 1024 * 1024 / frame_bytes).clamp(workers, workers * 3);
        let next_idx = AtomicU64::new(0);
        let cancel = AtomicBool::new(false);
        let (tx, rx) = mpsc::sync_channel::<Result<(u64, Vec<u8>)>>(max_inflight);

        std::thread::scope(|scope| {
            for _ in 0..workers {
                let tx = tx.clone();
                let next_idx = &next_idx;
                let cancel = &cancel;
                scope.spawn(move || {
                    let mut cache = aiv_render_cpu::Cache::default();
                    while !cancel.load(Ordering::Relaxed) {
                        let i = next_idx.fetch_add(1, Ordering::Relaxed);
                        if i >= total_frames {
                            break;
                        }
                        let rendered = aiv_render_cpu::render_cached(
                            &p.movie,
                            &p.assets,
                            p.movie.tick(i),
                            size,
                            &mut cache,
                        )
                        .map(|pix| (i, pix.take()));
                        let is_err = rendered.is_err();
                        if tx.send(rendered).is_err() || is_err {
                            cancel.store(true, Ordering::Relaxed);
                            break;
                        }
                    }
                });
            }
            drop(tx);

            let mut ready: BTreeMap<u64, Vec<u8>> = BTreeMap::new();
            let mut next_write = 0u64;
            let write_res: Result<()> = (|| {
                for msg in rx {
                    let (idx, bytes) = msg?;
                    ready.insert(idx, bytes);
                    while let Some(buf) = ready.remove(&next_write) {
                        progress(next_write)?;
                        pipe.write_all(&buf)?;
                        next_write += 1;
                    }
                }
                while let Some(buf) = ready.remove(&next_write) {
                    progress(next_write)?;
                    pipe.write_all(&buf)?;
                    next_write += 1;
                }
                ensure!(
                    next_write == total_frames,
                    "parallel export stopped early at frame {next_write}/{total_frames}"
                );
                Ok(())
            })();
            if write_res.is_err() {
                cancel.store(true, Ordering::Relaxed);
            }
            write_res
        })
    })();
    if result.is_err() {
        let _ = proc.kill();
    }
    let status = proc.wait()?;
    drop(soundtrack);
    result?;
    ensure!(status.success(), "ffmpeg failed");
    progress(total_frames)?;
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
