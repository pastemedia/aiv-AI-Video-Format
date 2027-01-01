//! Structured Point-at-Frame Director Notes for Human + AI co-directing.
//!
//! Humans pin notes directly on frames, regions, or time ranges in `aiv-studio`
//! (or via JSON sidecar `<stem>.notes.json`). Both MCP agents (`aiv mcp`) and
//! general-purpose chat AIs (via 1-click copied briefs) read these exact
//! scene/time/object coordinates and resolve them with SHA-256-guarded patches.
use crate::lint::FrameLayout;
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

pub const MAX_NOTES: usize = 256;
pub const MAX_NOTES_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_NOTE_TEXT: usize = 2000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NoteStatus {
    Open,
    Resolved,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DirectorNote {
    pub id: String,
    pub status: NoteStatus,
    pub scene_id: String,
    pub time_sec: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_sec: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub point: Option<[f64; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub region: Option<[f64; 4]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub object_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub object_bounds: Option<[f64; 4]>,
    pub text: String,
    #[serde(default = "default_author")]
    pub author: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub base_source_sha256: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolution: Option<String>,
}

fn default_author() -> String {
    "human".to_owned()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayerLock {
    pub scene_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub object_id: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct NotesBook {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default)]
    pub notes: Vec<DirectorNote>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub locks: Vec<LayerLock>,
}

fn default_version() -> u32 {
    1
}

/// Canonical sidecar path for a movie's Director Notes (`film.aiv` -> `film.notes.json`).
pub fn sidecar_path(movie_path: &Path) -> PathBuf {
    let stem = movie_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("movie");
    let parent = movie_path.parent().unwrap_or_else(|| Path::new("."));
    parent.join(format!("{stem}.notes.json"))
}

pub fn validate_note(note: &DirectorNote) -> Result<()> {
    ensure!(
        !note.id.trim().is_empty() && note.id.len() <= 64,
        "note id must be 1..=64 bytes"
    );
    ensure!(
        !note.scene_id.trim().is_empty() && note.scene_id.len() <= 64,
        "note scene_id must be 1..=64 bytes"
    );
    ensure!(
        note.time_sec.is_finite() && note.time_sec >= 0.0,
        "note time_sec must be non-negative"
    );
    if let Some(end) = note.end_sec {
        ensure!(
            end.is_finite() && end >= note.time_sec,
            "note end_sec must be >= time_sec"
        );
    }
    if let Some([x, y]) = note.point {
        ensure!(x.is_finite() && y.is_finite(), "note point must be finite");
    }
    if let Some([x, y, w, h]) = note.region {
        ensure!(
            x.is_finite() && y.is_finite() && w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0,
            "note region [x,y,w,h] must have positive width and height"
        );
    }
    ensure!(
        !note.text.trim().is_empty() && note.text.len() <= MAX_NOTE_TEXT,
        "note text must be 1..={MAX_NOTE_TEXT} bytes"
    );
    if let Some(res) = &note.resolution {
        ensure!(
            res.len() <= MAX_NOTE_TEXT,
            "note resolution exceeds {MAX_NOTE_TEXT} bytes"
        );
    }
    Ok(())
}

impl NotesBook {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.version == 1,
            "unsupported notes version {}",
            self.version
        );
        ensure!(
            self.notes.len() <= MAX_NOTES,
            "maximum {MAX_NOTES} director notes per movie"
        );
        ensure!(
            self.locks.len() <= MAX_NOTES,
            "maximum {MAX_NOTES} layer locks per movie"
        );
        for n in &self.notes {
            validate_note(n)?;
        }
        for lock in &self.locks {
            ensure!(
                !lock.scene_id.trim().is_empty() && lock.scene_id.len() <= 64,
                "lock scene_id must be 1..=64 bytes"
            );
            if let Some(oid) = &lock.object_id {
                ensure!(
                    !oid.trim().is_empty() && oid.len() <= 512,
                    "lock object_id must be 1..=512 bytes"
                );
            }
        }
        Ok(())
    }

    pub fn is_locked(&self, scene_id: &str, object_id: Option<&str>) -> bool {
        self.locks.iter().any(|lock| {
            if lock.scene_id != scene_id {
                return false;
            }
            match (&lock.object_id, object_id) {
                (None, _) => true,
                (Some(lid), Some(oid)) => lid == oid || oid.starts_with(&format!("{lid}__")),
                (Some(_), None) => false,
            }
        })
    }

    /// Check locks using both prefix matching and the real `Node.parent` hierarchy inside `movie`.
    pub fn is_locked_in_movie(
        &self,
        movie: &aiv_ir::Movie,
        scene_id: &str,
        object_id: Option<&str>,
    ) -> bool {
        if self.is_locked(scene_id, object_id) {
            return true;
        }
        let Some(oid) = object_id else {
            return false;
        };
        let Some(scene) = movie.scenes.iter().find(|s| s.id == scene_id) else {
            return false;
        };
        let mut cur = oid;
        for _ in 0..32 {
            let Some(node) = scene.nodes.iter().find(|n| n.id == cur) else {
                break;
            };
            let Some(parent) = node.parent.as_deref() else {
                break;
            };
            if self.is_locked(scene_id, Some(parent)) {
                return true;
            }
            cur = parent;
        }
        false
    }

    pub fn toggle_lock(&mut self, scene_id: &str, object_id: Option<String>) -> Result<bool> {
        ensure!(
            !scene_id.trim().is_empty() && scene_id.len() <= 64,
            "lock scene_id must be 1..=64 bytes"
        );
        let key = LayerLock {
            scene_id: scene_id.to_owned(),
            object_id: object_id.filter(|s| !s.trim().is_empty()),
        };
        if let Some(pos) = self.locks.iter().position(|l| l == &key) {
            self.locks.remove(pos);
            return Ok(false);
        }
        ensure!(
            self.locks.len() < MAX_NOTES,
            "maximum {MAX_NOTES} layer locks per movie"
        );
        self.locks.push(key);
        Ok(true)
    }

    pub fn check_patch_locks(&self, patch: &crate::patch::SemanticPatch) -> Result<()> {
        if self.locks.is_empty() {
            return Ok(());
        }
        use crate::patch::PatchOp;
        for op in &patch.ops {
            match op {
                PatchOp::SetObject { scene, object, .. }
                | PatchOp::RemoveObjectProperty { scene, object, .. }
                | PatchOp::AddTrack { scene, object, .. }
                | PatchOp::ClearTracks { scene, object, .. } => {
                    ensure!(
                        !self.is_locked(scene, Some(object)),
                        "layer '{scene}/{object}' is locked by human director; unlock it in Studio before patching"
                    );
                }
                PatchOp::SetScene { scene, .. } => {
                    ensure!(
                        !self.is_locked(scene, None),
                        "scene '{scene}' is locked by human director; unlock it in Studio before patching"
                    );
                }
                PatchOp::SetMovie { .. } => {}
            }
        }
        Ok(())
    }

    pub fn check_patch_locks_in_movie(
        &self,
        movie: &aiv_ir::Movie,
        patch: &crate::patch::SemanticPatch,
    ) -> Result<()> {
        if self.locks.is_empty() {
            return Ok(());
        }
        use crate::patch::PatchOp;
        for op in &patch.ops {
            match op {
                PatchOp::SetObject { scene, object, .. }
                | PatchOp::RemoveObjectProperty { scene, object, .. }
                | PatchOp::AddTrack { scene, object, .. }
                | PatchOp::ClearTracks { scene, object, .. } => {
                    ensure!(
                        !self.is_locked_in_movie(movie, scene, Some(object)),
                        "layer '{scene}/{object}' is locked by human director; unlock it in Studio before patching"
                    );
                }
                PatchOp::SetScene { scene, .. } => {
                    ensure!(
                        !self.is_locked_in_movie(movie, scene, None),
                        "scene '{scene}' is locked by human director; unlock it in Studio before patching"
                    );
                }
                PatchOp::SetMovie { .. } => {}
            }
        }
        Ok(())
    }

    pub fn next_id(&self) -> String {
        let mut idx = self.notes.len() + 1;
        loop {
            let candidate = format!("note-{idx}");
            if self.notes.iter().all(|n| n.id != candidate) {
                return candidate;
            }
            idx += 1;
        }
    }

    pub fn add(&mut self, mut note: DirectorNote) -> Result<DirectorNote> {
        if note.id.trim().is_empty() {
            note.id = self.next_id();
        }
        ensure!(
            self.notes.len() < MAX_NOTES,
            "maximum {MAX_NOTES} director notes per movie"
        );
        ensure!(
            self.notes.iter().all(|existing| existing.id != note.id),
            "duplicate director note id '{}'",
            note.id
        );
        validate_note(&note)?;
        self.notes.push(note.clone());
        Ok(note)
    }

    pub fn resolve(&mut self, id: &str, resolution: Option<String>) -> Result<&DirectorNote> {
        let note = self
            .notes
            .iter_mut()
            .find(|n| n.id == id)
            .with_context(|| format!("unknown director note '{id}'"))?;
        if let Some(res) = &resolution {
            ensure!(
                res.len() <= MAX_NOTE_TEXT,
                "resolution exceeds {MAX_NOTE_TEXT} bytes"
            );
        }
        note.status = NoteStatus::Resolved;
        note.resolution = resolution;
        Ok(note)
    }

    pub fn reopen(&mut self, id: &str) -> Result<&DirectorNote> {
        let note = self
            .notes
            .iter_mut()
            .find(|n| n.id == id)
            .with_context(|| format!("unknown director note '{id}'"))?;
        note.status = NoteStatus::Open;
        note.resolution = None;
        Ok(note)
    }

    pub fn delete(&mut self, id: &str) -> Result<()> {
        let before = self.notes.len();
        self.notes.retain(|n| n.id != id);
        ensure!(self.notes.len() < before, "unknown director note '{id}'");
        Ok(())
    }
}

/// Load a Director Notes book from disk (returning an empty version-1 book if missing).
pub fn load(path: &Path) -> Result<NotesBook> {
    if !path.exists() {
        return Ok(NotesBook {
            version: 1,
            notes: Vec::new(),
            locks: Vec::new(),
        });
    }
    let bytes = crate::bounded(path, MAX_NOTES_BYTES)?;
    let book: NotesBook = serde_json::from_slice(&bytes)
        .with_context(|| format!("parse director notes '{}'", path.display()))?;
    book.validate()?;
    Ok(book)
}

/// Atomically persist a Director Notes book to disk using a unique temp file.
pub fn save(path: &Path, book: &NotesBook) -> Result<()> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    book.validate()?;
    let bytes = serde_json::to_vec_pretty(book)?;
    ensure!(bytes.len() <= MAX_NOTES_BYTES, "notes file exceeds 2 MiB");
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)?;
    let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp_path = parent.join(format!(
        ".{}.{}.{seq}.tmp",
        path.file_name().and_then(|s| s.to_str()).unwrap_or("notes"),
        std::process::id(),
    ));
    let write_res = (|| -> Result<()> {
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp_path)?;
        f.write_all(&bytes)?;
        f.sync_all()?;
        Ok(())
    })();
    if let Err(err) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(err);
    }
    if let Err(err) = fs::rename(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(err.into());
    }
    Ok(())
}

/// Find the topmost visible object whose world bounding box contains `point`.
/// Prefers concrete leaf objects (`image`, `text`, `rect`, `circle`) over `group`
/// containers, walking back-to-front in reverse painter order.
pub fn hit_test(layout: &FrameLayout, [px, py]: [f64; 2]) -> Option<(String, [f64; 4])> {
    let mut fallback: Option<(String, [f64; 4])> = None;
    for node in layout.nodes.iter().rev() {
        if !node.visible || node.opacity <= 0.01 {
            continue;
        }
        let Some(b) = &node.bounds else {
            continue;
        };
        if px >= b.x && px <= b.x + b.w && py >= b.y && py <= b.y + b.h {
            if node.kind != "group" {
                return Some((node.id.clone(), [b.x, b.y, b.w, b.h]));
            }
            if fallback.is_none() {
                fallback = Some((node.id.clone(), [b.x, b.y, b.w, b.h]));
            }
        }
    }
    fallback
}

/// Format a compact, self-contained handoff prompt for any general-purpose AI
/// (ChatGPT, Gemini, Claude) to produce a SHA-256-guarded semantic patch for this note.
pub fn format_prompt_brief(note: &DirectorNote, movie_title: &str) -> String {
    let mut out = format!(
        "Omega AIV Director Note for \"{movie_title}\":\n\
         - Note ID: {}\n\
         - Scene: {} at {:.2}s",
        note.id, note.scene_id, note.time_sec
    );
    if let Some(end) = note.end_sec {
        out.push_str(&format!("–{end:.2}s"));
    }
    out.push('\n');
    if let Some(obj) = &note.object_id {
        out.push_str(&format!("- Target Object: {obj}"));
        if let Some([x, y, w, h]) = note.object_bounds {
            out.push_str(&format!(" (bounds [{x:.0}, {y:.0}, {w:.0}x{h:.0}])"));
        }
        out.push('\n');
    }
    if let Some([x, y]) = note.point {
        out.push_str(&format!("- Pin Location: [{x:.0}, {y:.0}]\n"));
    }
    if let Some([x, y, w, h]) = note.region {
        out.push_str(&format!(
            "- Highlighted Region: [{x:.0}, {y:.0}, {w:.0}x{h:.0}]\n"
        ));
    }
    if !note.base_source_sha256.is_empty() {
        out.push_str(&format!(
            "- base_source_sha256: {}\n",
            note.base_source_sha256
        ));
    }
    out.push_str(&format!("\nHuman Direction:\n{}\n\n", note.text));
    out.push_str(
        "Return a valid Omega AIV semantic patch JSON (version: 1, base_source_sha256, ops: [...]) \
         to apply cleanly via `aiv patch` or Studio's Review Patch.",
    );
    out
}
