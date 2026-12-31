use aiv_compiler::Project;
use anyhow::{Context, Result};
use std::{io::Write, path::PathBuf};

pub struct Recovery {
    dir: PathBuf,
    slot: Option<PathBuf>,
}
impl Recovery {
    pub fn local() -> Option<Self> {
        let dir = std::env::var_os("AIV_RECOVERY_DIR")
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os(if cfg!(windows) {
                    "LOCALAPPDATA"
                } else {
                    "HOME"
                })
                .map(|home| PathBuf::from(home).join(".omega-aiv/recovery"))
            })?;
        Some(Self { dir, slot: None })
    }
    pub fn latest(&self) -> Option<PathBuf> {
        std::fs::read_dir(&self.dir)
            .ok()?
            .flatten()
            .filter(|f| {
                f.file_type().is_ok_and(|t| t.is_file())
                    && f.file_name().to_string_lossy().ends_with(".aiv")
            })
            .max_by_key(|f| f.metadata().and_then(|m| m.modified()).ok())
            .map(|f| f.path())
    }
    pub fn reset(&mut self) {
        self.slot = None
    }
    pub fn save(&mut self, p: &Project) -> Result<()> {
        std::fs::create_dir_all(&self.dir)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&self.dir, std::fs::Permissions::from_mode(0o700));
        }
        let mut file = tempfile::NamedTempFile::new_in(&self.dir)?;
        file.write_all(&p.encode()?)?;
        file.as_file().sync_all()?;
        aiv_compiler::open(file.path())?;
        if let Some(slot) = &self.slot {
            file.persist(slot)?;
        } else {
            let mut bytes = [0; 12];
            getrandom::fill(&mut bytes)
                .ok()
                .context("recovery filename")?;
            let slot = self
                .dir
                .join(format!("{}.aiv", &aiv_container::hash(&bytes)[..24]));
            file.persist_noclobber(&slot)?;
            self.slot = Some(slot);
            self.prune();
        }
        Ok(())
    }
    fn prune(&self) {
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return;
        };
        let mut files: Vec<_> = entries
            .flatten()
            .filter(|f| {
                f.file_type().is_ok_and(|t| t.is_file())
                    && f.file_name().to_string_lossy().ends_with(".aiv")
                    && self.slot.as_deref() != Some(f.path().as_path())
            })
            .map(|f| (f.metadata().and_then(|m| m.modified()).ok(), f.path()))
            .collect();
        if files.len() < 10 {
            return;
        }
        files.sort_by_key(|(time, _)| *time);
        for (_, path) in files.iter().take(files.len() - 9) {
            let _ = std::fs::remove_file(path);
        }
    }
}
