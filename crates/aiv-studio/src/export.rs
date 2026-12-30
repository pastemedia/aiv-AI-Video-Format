//! A single background export owns its snapshot and temporary output.
use anyhow::{Context, Result, ensure};
use serde_json::json;
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
    },
    thread::JoinHandle,
};

#[derive(Default)]
struct Progress {
    frame: AtomicU64,
    cancelled: AtomicBool,
}
pub struct Job {
    progress: Arc<Progress>,
    total: u64,
    worker: Option<JoinHandle<Result<tempfile::TempDir>>>,
    output: Option<tempfile::TempDir>,
}
impl Job {
    pub fn start(project: &aiv_compiler::Project, preset: &str) -> Result<Self> {
        let total = project.movie.frames();
        ensure!(
            project.movie.duration <= 48000 * 600 && total <= 36000,
            "Use the CLI for exports over 10 minutes or 36,000 frames"
        );
        let [w, h] = project.movie.size;
        let size = match preset {
            "full" => [w, h],
            "720" | "1080" => {
                let scale = f64::min(1., preset.parse::<f64>()? / f64::from(w.min(h)));
                [w, h].map(|v| ((v as f64 * scale / 2.).round() as u32).max(1) * 2)
            }
            _ => anyhow::bail!("Unknown export resolution"),
        };
        let progress = Arc::new(Progress::default());
        let state = progress.clone();
        let bytes = project.encode()?;
        let worker = std::thread::Builder::new().spawn(move || {
            let project = super::package(&bytes)?;
            drop(bytes);
            let dir = tempfile::tempdir()?;
            aiv_export::video(&project, size, &dir.path().join("movie.mp4"), |i| {
                ensure!(!state.cancelled.load(Relaxed), "Export cancelled");
                state.frame.store(i, Relaxed);
                Ok(())
            })?;
            Ok(dir)
        })?;
        Ok(Self {
            progress,
            total,
            worker: Some(worker),
            output: None,
        })
    }
    pub fn running(&self) -> bool {
        self.worker.as_ref().is_some_and(|w| !w.is_finished())
    }
    pub fn status(&mut self) -> Result<Vec<u8>> {
        if !self.running()
            && let Some(w) = self.worker.take()
        {
            self.output = Some(
                w.join()
                    .map_err(|_| anyhow::anyhow!("Export worker stopped"))??,
            );
        }
        ensure!(
            self.worker.is_some() || self.output.is_some(),
            "Export failed"
        );
        Ok(serde_json::to_vec(
            &json!({"frame":self.progress.frame.load(Relaxed),"total":self.total,"ready":self.output.is_some()}),
        )?)
    }
    pub fn file(&self) -> Result<std::fs::File> {
        let dir = self.output.as_ref().context("No completed export")?;
        Ok(std::fs::File::open(dir.path().join("movie.mp4"))?)
    }
    pub fn cancel(&self) {
        self.progress.cancelled.store(true, Relaxed);
    }
}
impl Drop for Job {
    fn drop(&mut self) {
        self.cancel();
    }
}
