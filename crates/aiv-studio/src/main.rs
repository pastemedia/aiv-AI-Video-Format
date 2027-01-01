//! Local, single-document editor. No request can name a file on the host.
mod collab;
mod export;
mod recovery;
use aiv_assets::Assets;
use aiv_compiler::{Project, compile_source};
use aiv_container::MIB;
use aiv_export::import as video;
use anyhow::{Context, Result, bail, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::json;
use std::{
    collections::BTreeMap,
    io::{Read, Write},
    path::PathBuf,
};
use tiny_http::{Header, Method, Request, Response, Server};

type OptionalChunks = Vec<(String, Vec<u8>)>;

struct Editor {
    project: Project,
    pool: Assets,
    optional: OptionalChunks,
    revision: u64,
    recovery: Option<recovery::Recovery>,
    autosave: String,
    job: Option<export::Job>,
    cache: aiv_render_cpu::Cache,
    watch_path: Option<PathBuf>,
    watch_hash: Option<String>,
    notes_path: Option<PathBuf>,
    notes_hash: Option<String>,
    notes: aiv_compiler::notes::NotesBook,
    imported_components: BTreeMap<String, serde_json::Value>,
}
fn package(bytes: &[u8]) -> Result<Project> {
    Ok(package_with_optional(bytes)?.0)
}
fn package_with_optional(bytes: &[u8]) -> Result<(Project, OptionalChunks)> {
    let mut tmp = tempfile::NamedTempFile::new()?;
    tmp.write_all(bytes)?;
    let project = aiv_compiler::open(tmp.path())?;
    let optional = aiv_compiler::optional_chunks(tmp.path())?;
    Ok((project, optional))
}
fn demo() -> Result<Project> {
    package(include_bytes!("../../../examples/output/orbit.aiv"))
}
fn content(req: &mut Request, limit: usize) -> Result<Vec<u8>> {
    ensure!(
        req.body_length().is_some_and(|n| n <= limit),
        "Missing length or file too large"
    );
    let mut bytes = vec![];
    req.as_reader()
        .take((limit + 1) as u64)
        .read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= limit, "Input too large");
    Ok(bytes)
}
fn preview_size([w, h]: [u32; 2]) -> [u32; 2] {
    let factor = (960. / w as f64).min(640. / h as f64).min(1.);
    [w, h].map(|n| ((n as f64 * factor).round() as u32).max(1))
}
fn poster_size([w, h]: [u32; 2]) -> [u32; 2] {
    let factor = (640. / w as f64).min(360. / h as f64).min(1.);
    [w, h].map(|n| ((n as f64 * factor).round() as u32).max(1))
}
fn file_hash(path: &std::path::Path, max: usize) -> Option<String> {
    aiv_compiler::bounded(path, max)
        .ok()
        .map(|b| aiv_container::hash(&b))
}
fn cinema_presets_json() -> Result<Vec<u8>> {
    let mut styles = serde_json::Map::new();
    for name in [
        "klaus",
        "ghibli",
        "cinema",
        "golden",
        "moonlight",
        "anime",
        "noir",
    ] {
        styles.insert(
            name.into(),
            serde_json::to_value(aiv_compiler::story::style_grade(name)?)?,
        );
    }
    let mut lighting = serde_json::Map::new();
    for name in [
        "klaus-warm",
        "klaus-cool",
        "golden-rim",
        "moonlight",
        "cel-ink",
        "glow-warm",
        "glow-cool",
    ] {
        lighting.insert(
            name.into(),
            serde_json::to_value(aiv_compiler::story::lighting_fx(name)?)?,
        );
    }
    Ok(serde_json::to_vec(&json!({
        "styles": styles,
        "lighting": lighting,
    }))?)
}
impl Editor {
    #[cfg(test)]
    fn new(project: Project) -> Self {
        Self::with_optional(project, Vec::new())
    }
    fn with_optional(project: Project, optional: OptionalChunks) -> Self {
        let mut pool = project.assets.clone();
        pool.retain(|k, _| !k.starts_with('@'));
        Self {
            project,
            pool,
            optional,
            revision: 0,
            recovery: None,
            autosave: String::new(),
            job: None,
            cache: aiv_render_cpu::Cache::default(),
            watch_path: None,
            watch_hash: None,
            notes_path: None,
            notes_hash: None,
            notes: aiv_compiler::notes::NotesBook {
                version: 1,
                notes: Vec::new(),
                locks: Vec::new(),
            },
            imported_components: BTreeMap::new(),
        }
    }
    fn attach_watch(&mut self, path: PathBuf) -> Result<()> {
        let notes_path = aiv_compiler::notes::sidecar_path(&path);
        self.watch_hash = file_hash(&path, 300 * MIB);
        self.notes = aiv_compiler::notes::load(&notes_path)?;
        self.notes_hash = file_hash(&notes_path, aiv_compiler::notes::MAX_NOTES_BYTES);
        self.watch_path = Some(path);
        self.notes_path = Some(notes_path);
        Ok(())
    }
    fn persist_watch_bytes(&mut self, bytes: &[u8]) -> Result<()> {
        let Some(path) = self.watch_path.clone() else {
            return Ok(());
        };
        aiv_container::save_with_overwrite(&path, bytes, true, true)?;
        self.watch_hash = Some(aiv_container::hash(bytes));
        Ok(())
    }
    fn persist_notes(&mut self) -> Result<()> {
        let Some(path) = self.notes_path.clone() else {
            return Ok(());
        };
        aiv_compiler::notes::save(&path, &self.notes)?;
        self.notes_hash = file_hash(&path, aiv_compiler::notes::MAX_NOTES_BYTES);
        Ok(())
    }
    fn commit_project(&mut self, next: Project) {
        self.job = None;
        self.project = next;
        let need_watch = self.watch_path.is_some();
        let need_rec = self.recovery.is_some();
        if !need_watch && !need_rec {
            self.autosave = "Autosave unavailable".into();
            return;
        }
        let encoded = self.encode();
        match encoded {
            Ok(bytes) => {
                if need_rec && let Some(rec) = self.recovery.as_mut() {
                    let rec_res = rec.save_bytes(&bytes);
                    if !need_watch {
                        self.autosave = match rec_res {
                            Ok(()) => "Autosaved".into(),
                            Err(e) => format!("Autosave failed: {e}"),
                        };
                    }
                }
                if need_watch {
                    self.autosave = match self.persist_watch_bytes(&bytes) {
                        Ok(()) => "Synced to disk".into(),
                        Err(e) => format!("Sync failed: {e}"),
                    };
                }
            }
            Err(e) => {
                self.autosave = if need_watch {
                    format!("Sync failed: {e}")
                } else {
                    format!("Autosave failed: {e}")
                };
            }
        }
    }
    fn sync_from_disk(&mut self) -> Result<serde_json::Value> {
        let mut movie_changed = false;
        let mut notes_changed = false;
        if let Some(path) = self.watch_path.clone()
            && let Some(disk_hash) = file_hash(&path, 300 * MIB)
            && self.watch_hash.as_deref() != Some(disk_hash.as_str())
        {
            let project = aiv_compiler::open(&path)?;
            let optional = aiv_compiler::optional_chunks(&path)?;
            for (k, v) in &project.assets {
                if !k.starts_with('@') {
                    self.pool.insert(k.clone(), v.clone());
                }
            }
            self.project = project;
            self.optional = optional;
            self.job = None;
            self.watch_hash = Some(disk_hash);
            self.revision += 1;
            movie_changed = true;
        }
        if let Some(npath) = self.notes_path.clone() {
            let disk_hash = file_hash(&npath, aiv_compiler::notes::MAX_NOTES_BYTES);
            if disk_hash != self.notes_hash {
                self.notes = aiv_compiler::notes::load(&npath)?;
                self.notes_hash = disk_hash;
                notes_changed = true;
            }
        }
        if movie_changed {
            let state: serde_json::Value = serde_json::from_slice(&self.state()?)?;
            Ok(json!({"changed": true, "reason": "movie", "state": state}))
        } else if notes_changed {
            Ok(json!({
                "changed": true,
                "reason": "notes",
                "notes": self.notes.notes,
                "locks": self.notes.locks
            }))
        } else {
            Ok(json!({"changed": false}))
        }
    }
    fn encode(&mut self) -> Result<Vec<u8>> {
        if self.optional.is_empty() {
            return self.project.encode();
        }
        let mut opt = self.optional.clone();
        if opt.iter().any(|(k, _)| k == "POST") {
            let mid = self.project.movie.frames() / 2;
            let size = poster_size(self.project.movie.size);
            let png = aiv_render_cpu::render_cached(
                &self.project.movie,
                &self.project.assets,
                self.project.movie.tick(mid),
                size,
                &mut self.cache,
            )?
            .encode_png()?;
            aiv_compiler::validate_optional("POST", &png)?;
            for (k, v) in &mut opt {
                if k == "POST" {
                    *v = png.clone();
                }
            }
        }
        let refs: Vec<(&str, Vec<u8>)> = opt.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
        self.project.encode_with_options(3, &refs)
    }
    fn storyboard(
        &self,
        req: &mut Request,
        files: bool,
    ) -> Result<(Project, Option<aiv_compiler::story::Plan>)> {
        #[derive(serde::Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Upload {
            story: String,
            files: std::collections::BTreeMap<String, String>,
        }
        let upload = if files {
            serde_json::from_slice::<Upload>(&content(req, 48 * MIB)?)?
        } else {
            Upload {
                story: String::from_utf8(content(req, MIB)?)?,
                files: Default::default(),
            }
        };
        ensure!(upload.files.len() <= 32, "attach up to 32 files");
        let watch_dir = self
            .watch_path
            .as_ref()
            .and_then(|p| p.parent())
            .and_then(|d| d.canonicalize().ok());
        let (project, plan) = aiv_compiler::story::compile_with_libraries(
            &upload.story,
            &[],
            |alias| {
                if let Some(encoded) = upload.files.get(alias) {
                    return video::story_asset(STANDARD.decode(encoded)?);
                }
                self.pool
                    .get(alias)
                    .cloned()
                    .context("attach an image, video, mesh, font or WAV with this name")
            },
            |lib_name| {
                let stem = lib_name.strip_suffix(".json").unwrap_or(lib_name);
                if let Some(encoded) = upload
                    .files
                    .get(lib_name)
                    .or_else(|| upload.files.get(stem))
                {
                    let raw = STANDARD.decode(encoded)?;
                    return String::from_utf8(raw).context("library must be UTF-8 JSON");
                }
                if let Some(dir) = &watch_dir {
                    for cand in [lib_name.to_owned(), format!("{stem}.json")] {
                        if cand.contains(['/', '\\']) || cand.starts_with('.') {
                            continue;
                        }
                        let path = dir.join(&cand);
                        if path.is_file() {
                            let real = path.canonicalize()?;
                            ensure!(real.starts_with(dir), "library outside watched directory");
                            let raw = aiv_compiler::bounded(
                                &real,
                                aiv_compiler::story::library::MAX_LIBRARY_BYTES,
                            )?;
                            return String::from_utf8(raw).context("library must be UTF-8 JSON");
                        }
                    }
                }
                bail!(
                    "Show Bible library '{lib_name}' not attached (attach its JSON file or open Studio in its folder)"
                )
            },
        )?;
        let mut bytes = self.pool.values().map(Vec::len).sum::<usize>();
        for (alias, data) in &project.assets {
            if alias.starts_with('@') {
                continue;
            }
            if let Some(existing) = self.pool.get(alias) {
                ensure!(
                    existing == data,
                    "Asset {alias} already exists with different artwork. Choose a new name to preserve undo."
                );
            } else {
                bytes += data.len();
            }
        }
        ensure!(bytes <= 384 * MIB, "Studio asset budget exceeded");
        Ok((project, plan))
    }
    fn state(&self) -> Result<Vec<u8>> {
        let p = &self.project;
        let mut sizes = std::collections::BTreeMap::new();
        for n in p.movie.scenes.iter().flat_map(|s| &s.nodes) {
            if let aiv_ir::Shape::Text { value, size, font } = &n.shape {
                sizes.insert(
                    n.line.to_string(),
                    aiv_render_cpu::styled_text_size(
                        &p.assets[font],
                        value,
                        *size as f32,
                        n.typography.as_ref(),
                    )?,
                );
            }
        }
        let mut durations = std::collections::BTreeMap::new();
        for (name, b) in &self.pool {
            if aiv_assets::footage::is_video(b) {
                durations.insert(name, aiv_assets::footage::inspect(b)?.1);
            } else if aiv_assets::cel::is_cel(b) {
                durations.insert(name, aiv_assets::cel::inspect(b)?.duration_ticks);
            }
            if b.starts_with(b"RIFF") {
                durations.insert(name, aiv_audio::parse(b)?.frames());
            }
        }
        let watching = self.watch_path.as_ref().map(|path| {
            path.file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("watched.aiv")
                .to_owned()
        });
        Ok(serde_json::to_vec(&json!({
            "autosave": self.autosave,
            "recover": self.recovery.as_ref().and_then(recovery::Recovery::latest).is_some(),
            "durations": durations,
            "revision": self.revision,
            "source_sha256": aiv_container::hash(p.source.as_bytes()),
            "watching": watching,
            "notes": self.notes.notes,
            "locks": self.notes.locks,
            "lint": aiv_compiler::lint::lint(p),
            "movie": p.movie,
            "source": p.source,
            "sizes": sizes,
            "preview": preview_size(p.movie.size),
            "audio": aiv_audio::has_audio(&p.movie),
            "assets": self.pool.keys().collect::<Vec<_>>()
        }))?)
    }
    fn route(&mut self, req: &mut Request, base: &str) -> Result<(&'static str, Vec<u8>)> {
        let url = req
            .url()
            .strip_prefix(base)
            .context("Unknown session")?
            .to_owned();
        if req.method() == &Method::Get {
            return Ok(match url.as_str() {
                "" => (
                    "text/html; charset=utf-8",
                    include_bytes!("../ui/index.html").to_vec(),
                ),
                "prompt.txt" => (
                    "text/plain; charset=utf-8",
                    aiv_compiler::story::PROMPT.as_bytes().to_vec(),
                ),
                "cinema-prompt.txt" => (
                    "text/plain; charset=utf-8",
                    aiv_compiler::story::CINEMA_PROMPT.as_bytes().to_vec(),
                ),
                "directions-prompt.txt" => (
                    "text/plain; charset=utf-8",
                    aiv_compiler::story::DIRECTIONS_PROMPT.as_bytes().to_vec(),
                ),
                "story-schema.json" => (
                    "application/schema+json",
                    aiv_compiler::story::SCHEMA.as_bytes().to_vec(),
                ),
                "cinema_harbor.json" => (
                    "application/json",
                    aiv_compiler::story::CINEMA_SAMPLE.as_bytes().to_vec(),
                ),
                "replay.json" => (
                    "application/json",
                    include_bytes!("../../../examples/replay.json").to_vec(),
                ),
                "ride.aivmj" => (
                    "application/octet-stream",
                    include_bytes!("../../../examples/ride.aivmj").to_vec(),
                ),
                "slipstream.json" => (
                    "application/json",
                    include_bytes!("../../../examples/slipstream.json").to_vec(),
                ),
                "crosswind.json" => (
                    "application/json",
                    include_bytes!("../../../examples/crosswind.json").to_vec(),
                ),
                "promenade.json" => (
                    "application/json",
                    include_bytes!("../../../examples/promenade.json").to_vec(),
                ),
                "starparty.json" => (
                    "application/json",
                    include_bytes!("../../../examples/starparty.json").to_vec(),
                ),
                "starlight.json" => (
                    "application/json",
                    include_bytes!("../../../examples/starlight.json").to_vec(),
                ),
                "kindness.json" => (
                    "application/json",
                    include_bytes!("../../../examples/kindness.json").to_vec(),
                ),
                "spotlight.json" => (
                    "application/json",
                    include_bytes!("../../../examples/spotlight.json").to_vec(),
                ),
                "cascade.json" => (
                    "application/json",
                    include_bytes!("../../../examples/cascade.json").to_vec(),
                ),
                "firefly.json" => (
                    "application/json",
                    include_bytes!("../../../examples/firefly.json").to_vec(),
                ),
                "nightshift.json" => (
                    "application/json",
                    include_bytes!("../../../examples/nightshift.json").to_vec(),
                ),
                "keyring.json" => (
                    "application/json",
                    include_bytes!("../../../examples/keyring.json").to_vec(),
                ),
                "parcel.json" => (
                    "application/json",
                    include_bytes!("../../../examples/parcel.json").to_vec(),
                ),
                "crossing.json" => (
                    "application/json",
                    include_bytes!("../../../examples/crossing.json").to_vec(),
                ),
                "rendezvous.json" => (
                    "application/json",
                    include_bytes!("../../../examples/rendezvous.json").to_vec(),
                ),
                "afterhours.json" => (
                    "application/json",
                    include_bytes!("../../../examples/afterhours.json").to_vec(),
                ),
                "roundtable.json" => (
                    "application/json",
                    include_bytes!("../../../examples/roundtable.json").to_vec(),
                ),
                "crew.json" => (
                    "application/json",
                    include_bytes!("../../../examples/crew.json").to_vec(),
                ),
                "summit.json" => (
                    "application/json",
                    include_bytes!("../../../examples/summit.json").to_vec(),
                ),
                "chime.json" => (
                    "application/json",
                    include_bytes!("../../../examples/chime.json").to_vec(),
                ),
                "keepsake.json" => (
                    "application/json",
                    include_bytes!("../../../examples/keepsake.json").to_vec(),
                ),
                "glow.json" => (
                    "application/json",
                    include_bytes!("../../../examples/glow.json").to_vec(),
                ),
                "relay.json" => (
                    "application/json",
                    include_bytes!("../../../examples/relay.json").to_vec(),
                ),
                "together.json" => (
                    "application/json",
                    include_bytes!("../../../examples/together.json").to_vec(),
                ),
                "arrival.json" => (
                    "application/json",
                    include_bytes!("../../../examples/arrival.json").to_vec(),
                ),
                "hurdles.json" => (
                    "application/json",
                    include_bytes!("../../../examples/hurdles.json").to_vec(),
                ),
                "compass.json" => (
                    "application/json",
                    include_bytes!("../../../examples/compass.json").to_vec(),
                ),
                "glance.json" => (
                    "application/json",
                    include_bytes!("../../../examples/glance.json").to_vec(),
                ),
                "parade.json" => (
                    "application/json",
                    include_bytes!("../../../examples/parade.json").to_vec(),
                ),
                "avenue.json" => (
                    "application/json",
                    include_bytes!("../../../examples/avenue.json").to_vec(),
                ),
                "vigil.json" => (
                    "application/json",
                    include_bytes!("../../../examples/vigil.json").to_vec(),
                ),
                "ascent.json" => (
                    "application/json",
                    include_bytes!("../../../examples/ascent.json").to_vec(),
                ),
                "ferry.json" => (
                    "application/json",
                    include_bytes!("../../../examples/ferry.json").to_vec(),
                ),
                "gust.json" => (
                    "application/json",
                    include_bytes!("../../../examples/gust.json").to_vec(),
                ),
                "lagoon.json" => (
                    "application/json",
                    include_bytes!("../../../examples/lagoon.json").to_vec(),
                ),
                "ramble.json" => (
                    "application/json",
                    include_bytes!("../../../examples/ramble.json").to_vec(),
                ),
                "beacon.json" => (
                    "application/json",
                    include_bytes!("../../../examples/beacon.json").to_vec(),
                ),
                "signal.json" => (
                    "application/json",
                    include_bytes!("../../../examples/signal.json").to_vec(),
                ),
                "journey.json" => (
                    "application/json",
                    include_bytes!("../../../examples/journey.json").to_vec(),
                ),
                "tarn.json" => (
                    "application/json",
                    include_bytes!("../../../examples/tarn.json").to_vec(),
                ),
                "delivery.json" => (
                    "application/json",
                    include_bytes!("../../../examples/delivery.json").to_vec(),
                ),
                "reunion.json" => (
                    "application/json",
                    include_bytes!("../../../examples/reunion.json").to_vec(),
                ),
                "ripple.json" => (
                    "application/json",
                    include_bytes!("../../../examples/ripple.json").to_vec(),
                ),
                "encore.json" => (
                    "application/json",
                    include_bytes!("../../../examples/encore.json").to_vec(),
                ),
                "tide.json" => (
                    "application/json",
                    include_bytes!("../../../examples/tide.json").to_vec(),
                ),
                "snowline.json" => (
                    "application/json",
                    include_bytes!("../../../examples/snowline.json").to_vec(),
                ),
                "radio.json" => (
                    "application/json",
                    include_bytes!("../../../examples/radio.json").to_vec(),
                ),
                "atlas.json" => (
                    "application/json",
                    include_bytes!("../../../examples/atlas.json").to_vec(),
                ),
                "lanterns.json" => (
                    "application/json",
                    include_bytes!("../../../examples/lanterns.json").to_vec(),
                ),
                "gift.json" => (
                    "application/json",
                    include_bytes!("../../../examples/gift.json").to_vec(),
                ),
                "gift.wav" => (
                    "audio/wav",
                    include_bytes!("../../../examples/gift.wav").to_vec(),
                ),
                "thanks.wav" => (
                    "audio/wav",
                    include_bytes!("../../../examples/thanks.wav").to_vec(),
                ),
                "stella.json" => (
                    "application/json",
                    include_bytes!("../../../examples/stella.json").to_vec(),
                ),
                "stella.wav" => (
                    "audio/wav",
                    include_bytes!("../../../examples/stella.wav").to_vec(),
                ),
                "hello.json" => (
                    "application/json",
                    include_bytes!("../../../examples/hello.json").to_vec(),
                ),
                "flight.json" => (
                    "application/json",
                    include_bytes!("../../../examples/flight.json").to_vec(),
                ),
                "story.json" => (
                    "application/json",
                    aiv_compiler::story::SAMPLE.as_bytes().to_vec(),
                ),
                "studio.css" => ("text/css", include_bytes!("../ui/studio.css").to_vec()),
                "workspace.js" => (
                    "application/javascript",
                    include_bytes!("../ui/workspace.js").to_vec(),
                ),
                "studio.js" => (
                    "application/javascript",
                    include_bytes!("../ui/studio.js").to_vec(),
                ),
                "director.js" => (
                    "application/javascript",
                    include_bytes!("../ui/director.js").to_vec(),
                ),
                "presets.json" => ("application/json", cinema_presets_json()?),
                _ => bail!("Not found"),
            });
        }
        ensure!(req.method() == &Method::Post, "POST required");
        let mut path = url.split('/');
        let op = path.next().unwrap_or("");
        let json = "application/json";
        if op == "state" {
            return Ok((json, self.state()?));
        }
        if op == "sync" {
            return Ok((json, serde_json::to_vec(&self.sync_from_disk()?)?));
        }
        let version = path.next().context("Missing revision")?.parse::<u64>()?;
        ensure!(
            version == self.revision,
            "Studio changed in another tab. Reload to continue."
        );
        let arg = path.next().unwrap_or("");
        let p = &self.project;
        match op {
            "frame" | "png" | "preview" => {
                let draft;
                let p = if op == "preview" {
                    draft =
                        compile_source(String::from_utf8(content(req, 16 * MIB)?)?, &self.pool)?;
                    &draft
                } else {
                    &self.project
                };
                let index = arg.parse::<u64>()?;
                ensure!(index < p.movie.frames(), "Frame out of range");
                let size = if op == "png" {
                    p.movie.size
                } else {
                    preview_size(p.movie.size)
                };
                let frame = aiv_render_cpu::render_cached(
                    &p.movie,
                    &p.assets,
                    p.movie.tick(index),
                    size,
                    &mut self.cache,
                )?;
                if op == "png" {
                    return Ok(("image/png", frame.encode_png()?));
                }
                return Ok(("application/octet-stream", frame.take()));
            }
            "story" => {
                let (story, plan) = self.storyboard(req, arg == "files")?;
                let movie = &story.movie;
                let index = ((u128::from(movie.scenes[0].end) * u128::from(movie.fps[0]))
                    / (96000 * u128::from(movie.fps[1])))
                .min(u128::from(movie.frames().saturating_sub(1)))
                    as u64;
                let size = preview_size(movie.size);
                let frame = aiv_render_cpu::render_cached(
                    movie,
                    &story.assets,
                    movie.tick(index),
                    size,
                    &mut self.cache,
                )?;
                return Ok((
                    json,
                    serde_json::to_vec(&json!({
                        "plan":plan,"source":story.source,"movie":movie,"preview":size,"index":index,
                        "pixels":STANDARD.encode(frame.data())
                    }))?,
                ));
            }
            "patch" => {
                let patch: aiv_compiler::ColorPatch =
                    serde_json::from_slice(&content(req, 64 * 1024)?)?;
                let scene = patch.scene.clone();
                let target = patch.object.clone();
                let next =
                    aiv_compiler::edit(compile_source(p.source.clone(), &self.pool)?, patch)?;
                return Ok((
                    json,
                    serde_json::to_vec(
                        &json!({"source":next.source,"scene":scene,"target":target}),
                    )?,
                ));
            }
            "semantic-patch" => {
                let patch: aiv_compiler::patch::SemanticPatch =
                    serde_json::from_slice(&content(req, 256 * 1024)?)?;
                self.notes.check_patch_locks_in_movie(&p.movie, &patch)?;
                let (next, outcome) = aiv_compiler::patch::apply(
                    compile_source(p.source.clone(), &self.pool)?,
                    &patch,
                )?;
                let report = aiv_compiler::lint::lint(&next);
                return Ok((
                    json,
                    serde_json::to_vec(
                        &json!({"source":next.source,"patch":outcome,"lint":report}),
                    )?,
                ));
            }
            "preview-semantic-patch" => {
                let patch: aiv_compiler::patch::SemanticPatch =
                    serde_json::from_slice(&content(req, 256 * 1024)?)?;
                self.notes.check_patch_locks_in_movie(&p.movie, &patch)?;
                let (next, outcome) = aiv_compiler::patch::apply(
                    compile_source(p.source.clone(), &self.pool)?,
                    &patch,
                )?;
                let req_frame = arg.parse::<u64>().unwrap_or(0);
                let before_idx = req_frame.min(p.movie.frames().saturating_sub(1));
                let after_idx = req_frame.min(next.movie.frames().saturating_sub(1));
                let size = preview_size(p.movie.size);
                let before_png =
                    aiv_render_cpu::render(&p.movie, &p.assets, p.movie.tick(before_idx), size)?
                        .encode_png()?;
                let after_png = aiv_render_cpu::render(
                    &next.movie,
                    &next.assets,
                    next.movie.tick(after_idx),
                    preview_size(next.movie.size),
                )?
                .encode_png()?;
                let report = aiv_compiler::lint::lint(&next);
                return Ok((
                    json,
                    serde_json::to_vec(&json!({
                        "frame": before_idx,
                        "before_png": format!("data:image/png;base64,{}", STANDARD.encode(before_png)),
                        "after_png": format!("data:image/png;base64,{}", STANDARD.encode(after_png)),
                        "patch": outcome,
                        "lint": report,
                    }))?,
                ));
            }
            "lint" => {
                let report = aiv_compiler::lint::lint(p);
                return Ok((json, serde_json::to_vec(&report)?));
            }
            "layout" => {
                let sec: f64 = if arg.is_empty() {
                    0.0
                } else {
                    arg.parse().context("expected seconds")?
                };
                let layout = aiv_compiler::lint::inspect_frame_layout(p, sec);
                return Ok((json, serde_json::to_vec(&layout)?));
            }
            "sheet" => {
                let overlay = arg == "overlay";
                let cs = aiv_render_cpu::sheet::render_contact_sheet(
                    &p.movie,
                    &p.assets,
                    &aiv_render_cpu::sheet::SheetOptions {
                        samples: 6,
                        cols: 3,
                        tile_size: [426, 240],
                        overlay,
                        times: Vec::new(),
                    },
                )?;
                return Ok(("image/png", cs.pixmap.encode_png()?));
            }
            "info" => {
                let b = self.pool.get(arg).context("Unknown media")?;
                let info = if b.starts_with(b"RIFF") {
                    json!({"ticks":aiv_audio::parse(b)?.frames(),"ext":"wav"})
                } else if aiv_assets::footage::is_video(b) {
                    let (size, duration) = aiv_assets::footage::inspect(b)?;
                    json!({"duration":duration,"size":size,"ext":"aivmj"})
                } else if aiv_assets::cel::is_cel(b) {
                    let ci = aiv_assets::cel::inspect(b)?;
                    json!({"duration":ci.duration_ticks,"size":ci.size,"frames":ci.frames,"ext":"aivcel"})
                } else if aiv_assets::mesh::is_mesh(b) {
                    let mi = aiv_assets::mesh::inspect(b)?;
                    json!({"vertices":mi.vertices,"triangles":mi.triangles,"materials":mi.materials,"ext":"aivmesh"})
                } else if aiv_assets::is_font(b) {
                    json!({"bytes":b.len(),"ext":if b.starts_with(b"OTTO"){"otf"}else{"ttf"}})
                } else {
                    json!({"size":aiv_assets::image_size(b)?,"ext":if aiv_assets::is_png(b){"png"}else{"svg"}})
                };
                return Ok((json, serde_json::to_vec(&info)?));
            }
            "extract" => {
                return Ok((
                    "application/octet-stream",
                    self.pool.get(arg).context("Unknown media")?.clone(),
                ));
            }
            "export" => {
                ensure!(
                    !self.job.as_ref().is_some_and(export::Job::running),
                    "Export already running"
                );
                self.job = Some(export::Job::start(p, arg)?);
                return Ok((json, b"{}".to_vec()));
            }
            "progress" => return Ok((json, self.job.as_mut().context("No export")?.status()?)),
            "cancel" => {
                if let Some(j) = &self.job {
                    j.cancel();
                }
                return Ok((json, b"{}".to_vec()));
            }
            "save" => {
                let data = self.encode()?;
                package(&data)?;
                return Ok(("application/octet-stream", data));
            }
            "audio" => {
                ensure!(
                    p.movie.duration <= 48000 * 600,
                    "Audio preview limited to 10 minutes"
                );
                let mut b = vec![];
                aiv_audio::write_wav(&p.movie, &p.assets, &mut b)?;
                return Ok(("audio/wav", b));
            }
            "waveform" => {
                let bins = arg.parse::<usize>().unwrap_or(240);
                let wf = collab::audio_waveforms(p, &self.pool, bins);
                return Ok((json, serde_json::to_vec(&wf)?));
            }
            "notes" => match arg {
                "add" => {
                    #[derive(serde::Deserialize)]
                    #[serde(deny_unknown_fields)]
                    struct AddNote {
                        scene_id: String,
                        time_sec: f64,
                        end_sec: Option<f64>,
                        point: Option<[f64; 2]>,
                        region: Option<[f64; 4]>,
                        object_id: Option<String>,
                        text: String,
                    }
                    let input: AddNote = serde_json::from_slice(&content(req, 64 * 1024)?)?;
                    let layout = aiv_compiler::lint::inspect_frame_layout(p, input.time_sec);
                    let (object_id, object_bounds) = if let Some(oid) = input.object_id {
                        let bounds = layout
                            .nodes
                            .iter()
                            .find(|n| n.id == oid)
                            .and_then(|n| n.bounds.as_ref().map(|b| [b.x, b.y, b.w, b.h]));
                        (Some(oid), bounds)
                    } else if let Some(pt) = input.point {
                        match aiv_compiler::notes::hit_test(&layout, pt) {
                            Some((oid, b)) => (Some(oid), Some(b)),
                            None => (None, None),
                        }
                    } else if let Some([rx, ry, rw, rh]) = input.region {
                        match aiv_compiler::notes::hit_test(&layout, [rx + rw * 0.5, ry + rh * 0.5])
                        {
                            Some((oid, b)) => (Some(oid), Some(b)),
                            None => (None, None),
                        }
                    } else {
                        (None, None)
                    };
                    let note = aiv_compiler::notes::DirectorNote {
                        id: String::new(),
                        status: aiv_compiler::notes::NoteStatus::Open,
                        scene_id: input.scene_id,
                        time_sec: input.time_sec,
                        end_sec: input.end_sec,
                        point: input.point,
                        region: input.region,
                        object_id,
                        object_bounds,
                        text: input.text,
                        author: "human".into(),
                        base_source_sha256: aiv_container::hash(p.source.as_bytes()),
                        resolution: None,
                    };
                    let added = self.notes.add(note)?;
                    self.persist_notes()?;
                    let prompt =
                        aiv_compiler::notes::format_prompt_brief(&added, &self.project.movie.title);
                    return Ok((
                        json,
                        serde_json::to_vec(&json!({
                            "note": added,
                            "prompt": prompt,
                            "notes": self.notes.notes,
                        }))?,
                    ));
                }
                "resolve" => {
                    #[derive(serde::Deserialize)]
                    #[serde(deny_unknown_fields)]
                    struct ResolveNote {
                        id: String,
                        resolution: Option<String>,
                        #[serde(default)]
                        reopen: bool,
                    }
                    let input: ResolveNote = serde_json::from_slice(&content(req, 16 * 1024)?)?;
                    if input.reopen {
                        self.notes.reopen(&input.id)?;
                    } else {
                        self.notes.resolve(&input.id, input.resolution)?;
                    }
                    self.persist_notes()?;
                    return Ok((
                        json,
                        serde_json::to_vec(&json!({"notes": self.notes.notes}))?,
                    ));
                }
                "delete" => {
                    #[derive(serde::Deserialize)]
                    #[serde(deny_unknown_fields)]
                    struct DeleteNote {
                        id: String,
                    }
                    let input: DeleteNote = serde_json::from_slice(&content(req, 4096)?)?;
                    self.notes.delete(&input.id)?;
                    self.persist_notes()?;
                    return Ok((
                        json,
                        serde_json::to_vec(&json!({"notes": self.notes.notes}))?,
                    ));
                }
                "brief" => {
                    #[derive(serde::Deserialize)]
                    #[serde(deny_unknown_fields)]
                    struct BriefNote {
                        id: String,
                    }
                    let input: BriefNote = serde_json::from_slice(&content(req, 4096)?)?;
                    let note = self
                        .notes
                        .notes
                        .iter()
                        .find(|n| n.id == input.id)
                        .context("Unknown director note")?;
                    let prompt =
                        aiv_compiler::notes::format_prompt_brief(note, &self.project.movie.title);
                    return Ok((json, serde_json::to_vec(&json!({"prompt": prompt}))?));
                }
                _ => bail!("Unknown notes action"),
            },
            "locks" => match arg {
                "toggle" => {
                    #[derive(serde::Deserialize)]
                    #[serde(deny_unknown_fields)]
                    struct ToggleLock {
                        scene_id: String,
                        #[serde(default)]
                        object_id: Option<String>,
                    }
                    let input: ToggleLock = serde_json::from_slice(&content(req, 4096)?)?;
                    let locked = self.notes.toggle_lock(&input.scene_id, input.object_id)?;
                    self.persist_notes()?;
                    return Ok((
                        json,
                        serde_json::to_vec(&json!({
                            "locked": locked,
                            "locks": self.notes.locks,
                        }))?,
                    ));
                }
                _ => bail!("Unknown locks action"),
            },
            "library" => match arg {
                "inspect" => {
                    let info = collab::inspect_bible(p, &self.pool, &self.imported_components)?;
                    return Ok((json, serde_json::to_vec(&info)?));
                }
                "export" => {
                    let extracted = aiv_compiler::story::library::extract_from_project(p, None)?;
                    return Ok((json, serde_json::to_vec_pretty(&extracted)?));
                }
                "import" => {
                    let raw = content(req, aiv_compiler::story::library::MAX_LIBRARY_BYTES)?;
                    let imported =
                        collab::import_bible(&raw, &mut self.pool, &mut self.imported_components)?;
                    self.revision += 1;
                    let bible = collab::inspect_bible(
                        &self.project,
                        &self.pool,
                        &self.imported_components,
                    )?;
                    return Ok((
                        json,
                        serde_json::to_vec(&json!({
                            "revision": self.revision,
                            "imported": imported,
                            "bible": bible,
                            "assets": self.pool.keys().collect::<Vec<_>>(),
                        }))?,
                    ));
                }
                "place" => {
                    let comp_id = path.next().context("Missing component id")?;
                    #[derive(serde::Deserialize)]
                    #[serde(deny_unknown_fields)]
                    struct PlaceReq {
                        scene_id: String,
                        center: Option<[f64; 2]>,
                    }
                    let input: PlaceReq = serde_json::from_slice(&content(req, 4096)?)?;
                    let center = input
                        .center
                        .unwrap_or([p.movie.size[0] as f64 * 0.5, p.movie.size[1] as f64 * 0.5]);
                    let (new_source, _inst_id) = collab::place_component_in_source(
                        p,
                        &self.imported_components,
                        comp_id,
                        &input.scene_id,
                        center,
                    )?;
                    let next = compile_source(new_source, &self.pool)?;
                    self.commit_project(next);
                }
                _ => bail!("Unknown library action"),
            },
            "asset-replace" => {
                let name = aiv_language::id(arg)?;
                let existing = self
                    .pool
                    .get(&name)
                    .with_context(|| format!("Unknown asset alias '{name}'"))?;
                let was_audio = existing.starts_with(b"RIFF");
                let old_len = existing.len();
                let bytes = content(req, 64 * MIB)?;
                let bytes = if !was_audio && bytes.starts_with(&[0xff, 0xd8]) {
                    aiv_assets::still_image(bytes)?
                } else {
                    bytes
                };
                ensure!(bytes.len() <= 64 * MIB, "asset exceeds 64 MiB");
                let total = self.pool.values().map(Vec::len).sum::<usize>();
                ensure!(
                    total.saturating_sub(old_len) + bytes.len() <= 384 * MIB,
                    "Asset budget exceeded"
                );
                if was_audio {
                    ensure!(
                        bytes.starts_with(b"RIFF"),
                        "Audio asset replacement must be WAV (or use voice ingest)"
                    );
                    aiv_audio::parse(&bytes)?;
                } else if aiv_assets::footage::is_video(&bytes) {
                    aiv_assets::footage::inspect(&bytes)?;
                } else if aiv_assets::cel::is_cel(&bytes) {
                    aiv_assets::cel::inspect(&bytes)?;
                } else if aiv_assets::mesh::is_mesh(&bytes) {
                    aiv_assets::mesh::decode(&bytes)?;
                } else if aiv_assets::is_font(&bytes) {
                    ensure!(bytes.len() <= 16 * MIB, "font exceeds 16 MiB");
                } else {
                    aiv_assets::validate_image(&bytes)?;
                }
                let mut next_pool = self.pool.clone();
                next_pool.insert(name, bytes);
                let next = compile_source(self.project.source.clone(), &next_pool)?;
                self.pool = next_pool;
                self.commit_project(next);
            }
            "gen" => {
                let body: serde_json::Value = serde_json::from_slice(&content(req, 64 * 1024)?)?;
                let alias = aiv_language::id(
                    body.get("alias")
                        .and_then(serde_json::Value::as_str)
                        .context("Missing alias")?,
                )?;
                let parse_hex = |s: &str| -> Result<[u8; 3]> {
                    let h = s.trim().trim_start_matches('#');
                    ensure!(
                        h.len() == 6 && h.bytes().all(|b| b.is_ascii_hexdigit()),
                        "expected #RRGGBB color"
                    );
                    let v = u32::from_str_radix(h, 16)?;
                    Ok([(v >> 16) as u8, (v >> 8) as u8, v as u8])
                };
                let mut extra_asset: Option<(String, Vec<u8>)> = None;
                let (bytes, payload_extra) = match arg {
                    "sfx" => {
                        let preset = body
                            .get("preset")
                            .and_then(serde_json::Value::as_str)
                            .context("Missing preset")?;
                        let dur = body.get("duration").and_then(serde_json::Value::as_f64);
                        let pitch = body
                            .get("pitch")
                            .and_then(serde_json::Value::as_f64)
                            .unwrap_or(1.0);
                        let seed = body
                            .get("seed")
                            .and_then(serde_json::Value::as_u64)
                            .unwrap_or(1);
                        let wav = aiv_audio::synth::render_sfx(preset, dur, pitch, seed)?;
                        let ticks = aiv_audio::parse(&wav)?.frames();
                        (
                            wav,
                            json!({"kind": "sfx", "ticks": ticks, "duration_sec": ticks as f64 / 48000.0}),
                        )
                    }
                    "music" => {
                        let mood = body
                            .get("mood")
                            .and_then(serde_json::Value::as_str)
                            .context("Missing mood")?;
                        let bpm = body
                            .get("bpm")
                            .and_then(serde_json::Value::as_f64)
                            .unwrap_or(132.0);
                        let dur = body
                            .get("duration")
                            .and_then(serde_json::Value::as_f64)
                            .unwrap_or(8.0);
                        let seed = body
                            .get("seed")
                            .and_then(serde_json::Value::as_u64)
                            .unwrap_or(1);
                        let wav = aiv_audio::synth::render_music(mood, bpm, dur, seed)?;
                        let ticks = aiv_audio::parse(&wav)?.frames();
                        (
                            wav,
                            json!({"kind": "music", "ticks": ticks, "duration_sec": ticks as f64 / 48000.0}),
                        )
                    }
                    "tts" => {
                        let text = body
                            .get("text")
                            .and_then(serde_json::Value::as_str)
                            .context("Missing text")?;
                        let voice = body
                            .get("voice")
                            .and_then(serde_json::Value::as_str)
                            .unwrap_or("hero");
                        let rate = body
                            .get("rate")
                            .and_then(serde_json::Value::as_f64)
                            .unwrap_or(1.0);
                        let engine = body
                            .get("engine")
                            .and_then(serde_json::Value::as_str)
                            .unwrap_or("builtin");
                        let res = aiv_audio::tts::synthesize(text, voice, engine, rate)?;
                        let ticks = aiv_audio::parse(&res.wav)?.frames();
                        let duration_sec = ticks as f64 / 48000.0;
                        let mouth_alias = body
                            .get("mouthAlias")
                            .and_then(serde_json::Value::as_str)
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(aiv_language::id)
                            .transpose()?;
                        if let Some(ref ma) = mouth_alias {
                            let cel = collab::bake_mouth_cel(&res.visemes, duration_sec)?;
                            extra_asset = Some((ma.clone(), cel));
                        }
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
                        (
                            res.wav,
                            json!({
                                "kind": "tts",
                                "engine": res.engine_used,
                                "ticks": ticks,
                                "duration_sec": duration_sec,
                                "mouthAlias": mouth_alias,
                                "visemes": visemes,
                            }),
                        )
                    }
                    "mesh" => {
                        let preset = body
                            .get("preset")
                            .and_then(serde_json::Value::as_str)
                            .unwrap_or("pirate-ship");
                        let color = body
                            .get("color")
                            .and_then(serde_json::Value::as_str)
                            .filter(|s| !s.trim().is_empty())
                            .map(parse_hex)
                            .transpose()?;
                        let accent = body
                            .get("accent")
                            .and_then(serde_json::Value::as_str)
                            .filter(|s| !s.trim().is_empty())
                            .map(parse_hex)
                            .transpose()?;
                        let mesh = aiv_assets::mesh::preset(preset, color, accent)?;
                        let raw = aiv_assets::mesh::encode(&mesh)?;
                        let info = aiv_assets::mesh::inspect(&raw)?;
                        (
                            raw,
                            json!({
                                "kind": "mesh",
                                "vertices": info.vertices,
                                "triangles": info.triangles,
                                "materials": info.materials,
                            }),
                        )
                    }
                    _ => bail!("Unknown gen kind '{arg}' (use sfx, music, tts, or mesh)"),
                };
                let old_len = self.pool.get(&alias).map_or(0, Vec::len)
                    + extra_asset
                        .as_ref()
                        .and_then(|(k, _)| self.pool.get(k))
                        .map_or(0, Vec::len);
                let new_len = bytes.len() + extra_asset.as_ref().map_or(0, |(_, b)| b.len());
                let total = self.pool.values().map(Vec::len).sum::<usize>();
                ensure!(
                    total.saturating_sub(old_len) + new_len <= 384 * MIB,
                    "Asset budget exceeded"
                );
                self.pool.insert(alias.clone(), bytes);
                let extra_referenced = if let Some((ma, cel)) = extra_asset {
                    let r = self.project.assets.contains_key(&ma);
                    self.pool.insert(ma, cel);
                    r
                } else {
                    false
                };
                if self.project.assets.contains_key(&alias) || extra_referenced {
                    let next = compile_source(self.project.source.clone(), &self.pool)?;
                    self.commit_project(next);
                } else {
                    self.job = None;
                }
                self.revision += 1;
                return Ok((
                    json,
                    serde_json::to_vec(&json!({
                        "revision": self.revision,
                        "alias": alias,
                        "info": payload_extra,
                        "assets": self.pool.keys().collect::<Vec<_>>(),
                    }))?,
                ));
            }
            "ingest-audio" => {
                let name = aiv_language::id(arg)?;
                let raw = content(req, 48 * MIB)?;
                let (wav, ticks) = collab::ingest_audio_bytes(&name, &raw)?;
                let old_len = self.pool.get(&name).map_or(0, Vec::len);
                let total = self.pool.values().map(Vec::len).sum::<usize>();
                ensure!(
                    total.saturating_sub(old_len) + wav.len() <= 384 * MIB,
                    "Asset budget exceeded"
                );
                self.pool.insert(name.clone(), wav);
                if self.project.assets.contains_key(&name) {
                    let next = compile_source(self.project.source.clone(), &self.pool)?;
                    self.commit_project(next);
                } else {
                    self.job = None;
                }
                self.revision += 1;
                return Ok((
                    json,
                    serde_json::to_vec(&json!({
                        "revision": self.revision,
                        "alias": name,
                        "ticks": ticks,
                        "duration_sec": ticks as f64 / 48000.0,
                        "assets": self.pool.keys().collect::<Vec<_>>(),
                    }))?,
                ));
            }
            "export-nle" => {
                return collab::export_nle_bytes(p, arg);
            }
            "edit" | "apply-story" | "apply-semantic-patch" => {
                let next = if op == "apply-story" {
                    let (project, _) = self.storyboard(req, arg == "files")?;
                    for (name, bytes) in &project.assets {
                        if !name.starts_with('@') {
                            self.pool
                                .entry(name.clone())
                                .or_insert_with(|| bytes.clone());
                        }
                    }
                    project
                } else if op == "apply-semantic-patch" {
                    let patch: aiv_compiler::patch::SemanticPatch =
                        serde_json::from_slice(&content(req, 256 * 1024)?)?;
                    self.notes.check_patch_locks_in_movie(&p.movie, &patch)?;
                    aiv_compiler::patch::apply(
                        compile_source(p.source.clone(), &self.pool)?,
                        &patch,
                    )?
                    .0
                } else {
                    let text = String::from_utf8(content(req, 16 * MIB)?)?;
                    compile_source(text, &self.pool)?
                };
                self.commit_project(next);
            }
            "video" => {
                let name = aiv_language::id(arg)?;
                let sound = format!("{name}_audio");
                ensure!(
                    !self.pool.contains_key(&name) && !self.pool.contains_key(&sound),
                    "Asset alias already exists"
                );
                let bytes = content(req, 128 * MIB)?;
                let (video, audio) = video::convert(&bytes)?;
                let (size, duration) = aiv_assets::footage::inspect(&video)?;
                ensure!(
                    self.pool.values().map(Vec::len).sum::<usize>()
                        + video.len()
                        + audio.as_ref().map_or(0, Vec::len)
                        <= 384 * MIB,
                    "Asset budget exceeded"
                );
                let mut audio_ticks = 0;
                if let Some(wav) = audio {
                    audio_ticks = aiv_audio::parse(&wav)?.frames();
                    self.pool.insert(sound, wav);
                }
                self.job = None;
                self.pool.insert(name, video);
                self.revision += 1;
                return Ok((
                    json,
                    serde_json::to_vec(
                        &json!({"revision":self.revision,"info":{"size":size,"duration":duration,"audio":audio_ticks}}),
                    )?,
                ));
            }
            "asset" => {
                let name = aiv_language::id(arg)?;
                ensure!(!self.pool.contains_key(&name), "Alias already exists");
                let bytes = content(req, 64 * MIB)?;
                let bytes = if bytes.starts_with(&[0xff, 0xd8]) {
                    aiv_assets::still_image(bytes)?
                } else {
                    bytes
                };
                ensure!(bytes.len() <= 64 * MIB, "image exceeds 64 MiB");
                ensure!(
                    self.pool.values().map(Vec::len).sum::<usize>() + bytes.len() <= 384 * MIB,
                    "Asset budget exceeded"
                );
                let info = if bytes.starts_with(b"RIFF") {
                    json!({"ticks":aiv_audio::parse(&bytes)?.frames()})
                } else if aiv_assets::footage::is_video(&bytes) {
                    let (size, duration) = aiv_assets::footage::inspect(&bytes)?;
                    json!({"size":size,"duration":duration})
                } else if aiv_assets::cel::is_cel(&bytes) {
                    let info = aiv_assets::cel::inspect(&bytes)?;
                    json!({"size":info.size,"duration":info.duration_ticks,"frames":info.frames,"loop":info.looping})
                } else if aiv_assets::mesh::is_mesh(&bytes) {
                    let info = aiv_assets::mesh::inspect(&bytes)?;
                    json!({"vertices":info.vertices,"triangles":info.triangles,"materials":info.materials})
                } else if aiv_assets::is_font(&bytes) {
                    ensure!(bytes.len() <= 16 * MIB, "font exceeds 16 MiB");
                    json!({"bytes":bytes.len(),"ext":if bytes.starts_with(b"OTTO"){"otf"}else{"ttf"}})
                } else {
                    json!({"size":aiv_assets::validate_image(&bytes)?})
                };
                self.job = None;
                self.pool.insert(name, bytes);
                self.revision += 1;
                return Ok((
                    json,
                    serde_json::to_vec(&json!({"revision":self.revision,"info":info}))?,
                ));
            }
            "open" | "demo" | "new" | "recover" => {
                let (next, optional) = match op {
                    "open" => package_with_optional(&content(req, 300 * MIB)?)?,
                    "demo" => (demo()?, Vec::new()),
                    "recover" => {
                        let path = self.recovery.as_ref()
                            .and_then(recovery::Recovery::latest)
                            .context("No recovery available")?;
                        (aiv_compiler::open(&path)?, aiv_compiler::optional_chunks(&path)?)
                    }
                    _ => (
                        compile_source(
                            "AIV 1.0\nTitle: \"Untitled\"\nSize: 1280x720\nFPS: 30\nDuration: 6s\nScene main from 0s to 6s\n  Background: #101B30\nEnd\n".to_owned(),
                            &Assets::new(),
                        )?,
                        Vec::new(),
                    ),
                };
                let rev = self.revision;
                let mut recovery = self.recovery.take();
                if let Some(r) = &mut recovery {
                    r.reset();
                }
                let keep_watch = op == "recover";
                let prev_watch = if keep_watch {
                    self.watch_path.take()
                } else {
                    None
                };
                let prev_watch_hash = if keep_watch {
                    self.watch_hash.take()
                } else {
                    None
                };
                let prev_notes_path = if keep_watch {
                    self.notes_path.take()
                } else {
                    None
                };
                let prev_notes_hash = if keep_watch {
                    self.notes_hash.take()
                } else {
                    None
                };
                let prev_notes = if keep_watch {
                    Some(self.notes.clone())
                } else {
                    None
                };
                let prev_components = if matches!(op, "open" | "recover") {
                    std::mem::take(&mut self.imported_components)
                } else {
                    BTreeMap::new()
                };
                *self = Self::with_optional(next, optional);
                self.recovery = recovery;
                self.revision = rev;
                self.watch_path = prev_watch;
                self.watch_hash = prev_watch_hash;
                self.notes_path = prev_notes_path;
                self.notes_hash = prev_notes_hash;
                if let Some(n) = prev_notes {
                    self.notes = n;
                }
                self.imported_components = prev_components;
            }
            _ => bail!("Unknown operation"),
        }
        self.revision += 1;
        Ok((json, self.state()?))
    }
}
fn header(key: &str, value: &str) -> Header {
    Header::from_bytes(key, value).unwrap()
}
const CSP: &str = "default-src 'self'; img-src 'self' data:; style-src 'self' 'unsafe-inline'; media-src blob:; frame-ancestors 'none'; object-src 'none'; base-uri 'none'";
fn single_header<'a>(req: &'a Request, name: &'static str) -> Option<&'a str> {
    let mut matches = req
        .headers()
        .iter()
        .filter(|h| h.field.equiv(name))
        .map(|h| h.value.as_str());
    let first = matches.next()?;
    matches.next().is_none().then_some(first)
}
fn main() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    let mut launch = true;
    let mut watch = false;
    let mut file = None;
    for a in args.by_ref() {
        if a == "--version" {
            println!("Omega AIV Studio {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        } else if a == "--help" || a == "-h" {
            println!("Usage: aiv-studio [--no-browser] [--watch] [--version] [FILE_OR_DIR]");
            return Ok(());
        } else if a == "--no-browser" {
            launch = false
        } else if a == "--watch" {
            watch = true
        } else if a.to_string_lossy().starts_with('-') {
            bail!("Unknown option {}", a.to_string_lossy());
        } else {
            file = Some(PathBuf::from(a))
        }
    }
    let (project, optional) = match &file {
        Some(p) if p.is_dir() => (aiv_compiler::compile(p)?, Vec::new()),
        Some(p) => (aiv_compiler::open(p)?, aiv_compiler::optional_chunks(p)?),
        None => (demo()?, Vec::new()),
    };
    let mut editor = Editor::with_optional(project, optional);
    if watch {
        let p = file
            .clone()
            .context("--watch requires an .aiv file path argument")?;
        ensure!(
            !p.is_dir(),
            "--watch requires an .aiv file path, not a directory"
        );
        editor.attach_watch(p)?;
    }
    editor.recovery = recovery::Recovery::local();
    let server = Server::http("127.0.0.1:0").map_err(|e| anyhow::anyhow!("{e}"))?;
    let host = server.server_addr().to_string();
    let origin = format!("http://{host}");
    let mut key = [0; 16];
    getrandom::fill(&mut key).map_err(|e| anyhow::anyhow!("{e}"))?;
    let base = format!("/{0:032x}/", u128::from_le_bytes(key));
    let url = format!("{origin}{base}");
    if let Some(wp) = &editor.watch_path {
        println!(
            "Omega AIV Studio  {url}\nLive-syncing {} (notes: {}). Press Ctrl+C to stop Studio.",
            wp.display(),
            editor
                .notes_path
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_default()
        );
    } else {
        println!("Omega AIV Studio  {url}\nKeep this window open. Press Ctrl+C to stop Studio.");
    }
    if launch && let Err(e) = open::that(&url) {
        eprintln!("Open the URL above in your browser. {e}")
    }
    for mut req in server.incoming_requests() {
        let permitted = single_header(&req, "Host") == Some(host.as_str())
            && (req.method() == &Method::Get
                || single_header(&req, "Origin") == Some(origin.as_str()));
        if permitted
            && req.method() == &Method::Post
            && req.url() == format!("{base}movie/{}", editor.revision)
            && let Some(job) = &editor.job
            && let Ok(file) = job.file()
        {
            let response = Response::from_file(file)
                .with_header(header("Content-Type", "video/mp4"))
                .with_header(header("Cache-Control", "no-store"))
                .with_header(header("X-Content-Type-Options", "nosniff"))
                .with_header(header("Referrer-Policy", "no-referrer"))
                .with_header(header("Content-Security-Policy", CSP));
            if req.respond(response).is_ok() {
                editor.job = None;
            }
            continue;
        }
        let (status, (mime, bytes)) = if !permitted {
            (403, ("text/plain", vec![]))
        } else {
            match editor.route(&mut req, &base) {
                Ok(data) => (200, data),
                Err(e) => (
                    400,
                    ("text/plain; charset=utf-8", format!("{e:#}").into_bytes()),
                ),
            }
        };
        let response = Response::from_data(bytes)
            .with_status_code(status)
            .with_header(header("Content-Type", mime))
            .with_header(header("Cache-Control", "no-store"))
            .with_header(header("X-Content-Type-Options", "nosniff"))
            .with_header(header("Referrer-Policy", "no-referrer"))
            .with_header(header("Content-Security-Policy", CSP));
        let _ = req.respond(response);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    const SAMPLE: &str = include_str!("../../../examples/sunrise/video.txt");
    fn post(editor: &mut Editor, url: &str, data: &'static str) -> Result<Vec<u8>> {
        let mut req = tiny_http::TestRequest::new()
            .with_path(url)
            .with_method(Method::Post)
            .with_body(data)
            .into();
        Ok(editor.route(&mut req, "/")?.1)
    }
    #[test]
    fn failed_and_conflicting_edits_are_transactional() {
        let mut e = Editor::new(demo().unwrap());
        let before = e.state().unwrap();
        assert!(post(&mut e, "/edit/0", "AIV 1.0").is_err());
        assert!(post(&mut e, "/edit/2", SAMPLE).is_err());
        assert_eq!(before, e.state().unwrap());
        post(&mut e, "/edit/0", SAMPLE).unwrap();
        assert_eq!(e.project.source, SAMPLE);
        assert!(post(&mut e, "/save/0", "").is_err());
    }
    #[test]
    fn preview_is_disposable() {
        let mut e = Editor::new(demo().unwrap());
        let before = e.state().unwrap();
        let draft = post(&mut e, "/preview/0/35", SAMPLE).unwrap();
        assert_ne!(post(&mut e, "/frame/0/35", "").unwrap(), draft);
        assert_eq!(before, e.state().unwrap());
        assert!(post(&mut e, "/frame/0/180", "").is_err());
        assert!(
            post(&mut e, "/png/0/0", "")
                .unwrap()
                .starts_with(b"\x89PNG")
        );
    }
    #[test]
    fn undo_can_resolve_unreferenced_assets() {
        let mut e = Editor::new(demo().unwrap());
        post(&mut e, "/edit/0", SAMPLE).unwrap();
        let saved = package(&post(&mut e, "/save/1", "").unwrap()).unwrap();
        assert!(!saved.assets.contains_key("iris"));
        post(
            &mut e,
            "/edit/1",
            include_str!("../../../examples/orbit/video.txt"),
        )
        .unwrap();
        let restored = package(&post(&mut e, "/save/2", "").unwrap()).unwrap();
        assert_eq!(restored.assets["iris"], e.pool["iris"]);
    }
    #[test]
    fn invalid_assets_do_not_replace_document() {
        let mut e = Editor::new(demo().unwrap());
        assert!(post(&mut e, "/asset/0/iris", "invalid").is_err());
        assert!(post(&mut e, "/asset/0/sample", "invalid").is_err());
        assert!(post(&mut e, "/open/0", "invalid").is_err());
        let deep_svg = "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 10 10'><g opacity='0.5'><g opacity='0.5'><g opacity='0.5'><rect width='10' height='10'/></g></g></g></svg>";
        assert!(post(&mut e, "/asset/0/deep", deep_svg).is_err());
        assert_eq!(e.revision, 0);
        assert_eq!(e.pool.len(), 1);
    }
    #[test]
    fn optional_chunks_survive_studio_edit_and_save() {
        let proj = demo().unwrap();
        let prov = br#"{"tool":"studio-test","signed":false}"#.to_vec();
        let poster_before = aiv_render_cpu::render(&proj.movie, &proj.assets, 0., [64, 36])
            .unwrap()
            .encode_png()
            .unwrap();
        let bytes = proj
            .encode_with_options(
                3,
                &[("PROV", prov.clone()), ("POST", poster_before.clone())],
            )
            .unwrap();
        let (opened, optional) = package_with_optional(&bytes).unwrap();
        assert_eq!(optional.len(), 2);
        let mut e = Editor::with_optional(opened, optional);
        post(&mut e, "/edit/0", SAMPLE).unwrap();
        let saved = post(&mut e, "/save/1", "").unwrap();
        let (_, saved_opt) = package_with_optional(&saved).unwrap();
        let saved_prov = saved_opt.iter().find(|(k, _)| k == "PROV").unwrap();
        assert_eq!(saved_prov.1, prov);
        let saved_post = saved_opt.iter().find(|(k, _)| k == "POST").unwrap();
        assert_ne!(saved_post.1, poster_before);
        aiv_compiler::validate_optional("POST", &saved_post.1).unwrap();
    }
    #[test]
    fn watch_sync_director_notes_and_cinema_presets() {
        let dir = tempfile::tempdir().unwrap();
        let aiv_path = dir.path().join("live.aiv");
        let proj = demo().unwrap();
        let initial_bytes = proj.encode().unwrap();
        std::fs::write(&aiv_path, &initial_bytes).unwrap();

        let mut e = Editor::new(aiv_compiler::open(&aiv_path).unwrap());
        e.attach_watch(aiv_path.clone()).unwrap();

        // 1. Cinema presets endpoint exposes all compiler presets.
        let mut get_presets: Request = tiny_http::TestRequest::new()
            .with_path("/presets.json")
            .with_method(Method::Get)
            .into();
        let presets: serde_json::Value =
            serde_json::from_slice(&e.route(&mut get_presets, "/").unwrap().1).unwrap();
        assert!(presets["styles"]["klaus"].is_object());
        assert!(presets["lighting"]["klaus-warm"].is_object());

        // 2. Pin a Point-at-Frame Director Note (auto-persisted to live.notes.json).
        let mut req_add: Request = tiny_http::TestRequest::new()
            .with_path("/notes/0/add")
            .with_method(Method::Post)
            .with_body(r#"{"scene_id":"orbit","time_sec":1.0,"point":[640.0,360.0],"text":"Brighten the center subject here"}"#)
            .into();
        let added: serde_json::Value =
            serde_json::from_slice(&e.route(&mut req_add, "/").unwrap().1).unwrap();
        assert_eq!(added["note"]["id"], "note-1");
        assert!(
            added["prompt"]
                .as_str()
                .unwrap()
                .contains("Brighten the center subject")
        );
        let notes_path = aiv_compiler::notes::sidecar_path(&aiv_path);
        assert!(notes_path.exists());

        // 3. Human edit auto-syncs back to watched .aiv and /sync reports no external echo.
        post(&mut e, "/edit/0", SAMPLE).unwrap();
        let synced_disk = aiv_compiler::open(&aiv_path).unwrap();
        assert_eq!(synced_disk.source, SAMPLE);
        let no_change: serde_json::Value =
            serde_json::from_slice(&post(&mut e, "/sync", "").unwrap()).unwrap();
        assert_eq!(no_change["changed"], false);

        // 4. External AI agent resolves the note & writes an updated .aiv on disk; /sync detects it.
        let mut book = aiv_compiler::notes::load(&notes_path).unwrap();
        book.resolve("note-1", Some("Applied warm glow".into()))
            .unwrap();
        aiv_compiler::notes::save(&notes_path, &book).unwrap();
        let note_sync: serde_json::Value =
            serde_json::from_slice(&post(&mut e, "/sync", "").unwrap()).unwrap();
        assert_eq!(note_sync["changed"], true);
        assert_eq!(note_sync["reason"], "notes");
        assert_eq!(note_sync["notes"][0]["status"], "resolved");

        std::fs::write(&aiv_path, &initial_bytes).unwrap();
        let movie_sync: serde_json::Value =
            serde_json::from_slice(&post(&mut e, "/sync", "").unwrap()).unwrap();
        assert_eq!(movie_sync["changed"], true);
        assert_eq!(movie_sync["reason"], "movie");
        assert_eq!(e.project.movie.title, proj.movie.title);

        // 5. Negative checks: invalid range and unknown note id.
        let mut req_bad: Request = tiny_http::TestRequest::new()
            .with_path(&format!("/notes/{}/add", e.revision))
            .with_method(Method::Post)
            .with_body(r#"{"scene_id":"s1","time_sec":2.0,"end_sec":1.0,"text":"invalid range"}"#)
            .into();
        assert!(e.route(&mut req_bad, "/").is_err());

        let mut req_del: Request = tiny_http::TestRequest::new()
            .with_path(&format!("/notes/{}/delete", e.revision))
            .with_method(Method::Post)
            .with_body(r#"{"id":"note-999"}"#)
            .into();
        assert!(e.route(&mut req_del, "/").is_err());
    }

    #[test]
    fn phase3_4_5_bible_swap_locks_diff_audio_and_nle() {
        let mut e = Editor::new(demo().unwrap());
        let scene_id = e.project.movie.scenes[0].id.clone();

        // 1. Show Bible inspect + export + import + 1-click component placement.
        let insp: serde_json::Value =
            serde_json::from_slice(&post(&mut e, "/library/0/inspect", "").unwrap()).unwrap();
        assert!(
            insp["thumbnails"]["iris"]
                .as_str()
                .unwrap()
                .starts_with("data:image/")
        );
        let exported: serde_json::Value =
            serde_json::from_slice(&post(&mut e, "/library/0/export", "").unwrap()).unwrap();
        assert_eq!(exported["name"], e.project.movie.title);
        assert!(exported["art"].is_array());

        const BIBLE_JSON: &str = r##"{
            "version": 1,
            "name": "Test Show Bible",
            "art": [
                {"id": "star_prop", "svg": "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 64 64'><circle cx='32' cy='32' r='26' fill='#FFD166'/></svg>"}
            ],
            "components": [
                {
                    "id": "lantern_rig",
                    "layers": [
                        {"id": "body", "kind": "image", "asset": "star_prop", "center": [0, 0], "size": [64, 64]},
                        {"id": "halo", "kind": "circle", "center": [0, 0], "radius": 18, "color": "#FFF2AA"}
                    ]
                }
            ]
        }"##;
        let imp: serde_json::Value =
            serde_json::from_slice(&post(&mut e, "/library/0/import", BIBLE_JSON).unwrap())
                .unwrap();
        assert_eq!(imp["imported"]["imported_art"], 1);
        assert_eq!(imp["imported"]["imported_components"], 1);
        assert_eq!(e.revision, 1);

        let place_body = Box::leak(
            json!({"scene_id": scene_id, "center": [320.0, 180.0]})
                .to_string()
                .into_boxed_str(),
        );
        let placed: serde_json::Value = serde_json::from_slice(
            &post(&mut e, "/library/1/place/lantern_rig", place_body).unwrap(),
        )
        .unwrap();
        assert_eq!(placed["revision"], 2);
        assert!(e.project.source.contains("Object lantern_rig group"));
        assert!(e.project.source.contains("Object lantern_rig__body image"));

        // Negative: placing unknown component fails without changing revision.
        assert!(post(&mut e, "/library/2/place/missing_comp", place_body).is_err());
        assert_eq!(e.revision, 2);

        // 2. Human Asset Swap in-place across all shots + negative check.
        const REPLACEMENT_SVG: &str = "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 64 64'><rect x='8' y='8' width='48' height='48' fill='#70E3C3'/></svg>";
        let swapped: serde_json::Value = serde_json::from_slice(
            &post(&mut e, "/asset-replace/2/star_prop", REPLACEMENT_SVG).unwrap(),
        )
        .unwrap();
        assert_eq!(swapped["revision"], 3);
        assert_eq!(e.pool["star_prop"], REPLACEMENT_SVG.as_bytes());
        assert!(post(&mut e, "/asset-replace/3/star_prop", "not-valid-art").is_err());
        assert!(post(&mut e, "/asset-replace/3/no_such_alias", REPLACEMENT_SVG).is_err());

        // 3. Human Voice Drop-In normalizes WAV into 48 kHz stereo PCM16 + negative route check.
        let sample_wav = include_bytes!("../../../examples/gift.wav");
        let (norm_wav, ticks) = collab::ingest_audio_bytes("director_voice", sample_wav).unwrap();
        assert!(ticks > 0);
        assert!(aiv_audio::parse(&norm_wav).is_ok());
        assert!(post(&mut e, "/ingest-audio/3/bad_voice", "not-audio").is_err());

        // 4. Human Layer Locks + Visual Before/After Patch Diff Preview + Apply.
        let lock_body = Box::leak(
            json!({"scene_id": scene_id, "object_id": "lantern_rig"})
                .to_string()
                .into_boxed_str(),
        );
        let lock_res: serde_json::Value =
            serde_json::from_slice(&post(&mut e, "/locks/3/toggle", lock_body).unwrap()).unwrap();
        assert_eq!(lock_res["locked"], true);

        let sha = aiv_container::hash(e.project.source.as_bytes());
        let patch_body = Box::leak(
            json!({
                "version": 1,
                "base_source_sha256": sha,
                "ops": [
                    {"op": "set_object", "scene": scene_id, "object": "lantern_rig__halo", "property": "Color", "value": "#FF4488"}
                ]
            })
            .to_string()
            .into_boxed_str(),
        );
        // Negative: parent group lock blocks child patch in both preview and apply!
        assert!(post(&mut e, "/preview-semantic-patch/3/0", patch_body).is_err());
        assert!(post(&mut e, "/apply-semantic-patch/3", patch_body).is_err());

        // Unlock -> visual diff preview returns before/after PNGs -> apply succeeds.
        let unlock_res: serde_json::Value =
            serde_json::from_slice(&post(&mut e, "/locks/3/toggle", lock_body).unwrap()).unwrap();
        assert_eq!(unlock_res["locked"], false);

        let preview_res: serde_json::Value = serde_json::from_slice(
            &post(&mut e, "/preview-semantic-patch/3/0", patch_body).unwrap(),
        )
        .unwrap();
        assert!(
            preview_res["before_png"]
                .as_str()
                .unwrap()
                .starts_with("data:image/png;base64,")
        );
        assert!(
            preview_res["after_png"]
                .as_str()
                .unwrap()
                .starts_with("data:image/png;base64,")
        );
        assert_ne!(preview_res["before_png"], preview_res["after_png"]);

        let applied: serde_json::Value =
            serde_json::from_slice(&post(&mut e, "/apply-semantic-patch/3", patch_body).unwrap())
                .unwrap();
        assert_eq!(applied["revision"], 4);
        assert!(e.project.source.contains("#FF4488"));

        // 5. Pro NLE Timeline Export (FCPXML 1.10 + OpenTimelineIO + negative check).
        let fcpxml = String::from_utf8(post(&mut e, "/export-nle/4/fcpxml", "").unwrap()).unwrap();
        assert!(fcpxml.contains("<fcpxml"));
        let otio: serde_json::Value =
            serde_json::from_slice(&post(&mut e, "/export-nle/4/otio", "").unwrap()).unwrap();
        assert!(otio["OTIO_SCHEMA"].as_str().unwrap().contains("Timeline"));
        assert!(post(&mut e, "/export-nle/4/edl", "").is_err());
    }

    #[test]
    fn studio_offline_generators_and_3d_mesh_roundtrip() {
        let mut e = Editor::new(demo().unwrap());

        // 1. Generate SFX, Music, TTS, and 3D Mesh directly into Studio asset pool.
        let sfx: serde_json::Value = serde_json::from_slice(
            &post(
                &mut e,
                "/gen/0/sfx",
                r#"{"alias":"slash_fx","preset":"sword-slash","pitch":1.1}"#,
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(sfx["revision"], 1);
        assert!(sfx["info"]["ticks"].as_u64().unwrap() > 10_000);
        assert!(e.pool.contains_key("slash_fx"));

        let bgm: serde_json::Value = serde_json::from_slice(
            &post(
                &mut e,
                "/gen/1/music",
                r#"{"alias":"sea_bgm","mood":"pirate-adventure","bpm":136,"duration":2.0}"#,
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(bgm["revision"], 2);
        assert!(e.pool.contains_key("sea_bgm"));

        let tts: serde_json::Value = serde_json::from_slice(
            &post(
                &mut e,
                "/gen/2/tts",
                r#"{"alias":"cap_line","text":"Set sail now!","voice":"hero","engine":"builtin"}"#,
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(tts["revision"], 3);
        assert!(
            !tts["info"]["visemes"].as_array().unwrap().is_empty(),
            "TTS must return lip-sync viseme cues"
        );

        let mesh: serde_json::Value = serde_json::from_slice(
            &post(
                &mut e,
                "/gen/3/mesh",
                r##"{"alias":"galleon","preset":"pirate-ship","color":"#9E5C30","accent":"#EEBC48"}"##,
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(mesh["revision"], 4);
        assert!(mesh["info"]["triangles"].as_u64().unwrap() > 20);

        // 2. Inspect .aivmesh via /info and /library/inspect.
        let info: serde_json::Value =
            serde_json::from_slice(&post(&mut e, "/info/4/galleon", "").unwrap()).unwrap();
        assert_eq!(info["ext"], "aivmesh");
        assert_eq!(info["triangles"], mesh["info"]["triangles"]);

        let bible: serde_json::Value =
            serde_json::from_slice(&post(&mut e, "/library/4/inspect", "").unwrap()).unwrap();
        assert_eq!(bible["mesh_assets"].as_array().unwrap().len(), 1);
        assert_eq!(bible["mesh_assets"][0]["alias"], "galleon");

        // 3. Negative checks: invalid gen kind, invalid SFX preset, bad hex color.
        assert!(post(&mut e, "/gen/4/unknown", r#"{"alias":"x"}"#).is_err());
        assert!(
            post(
                &mut e,
                "/gen/4/sfx",
                r#"{"alias":"bad_fx","preset":"nonexistent-sfx"}"#
            )
            .is_err()
        );
        assert!(
            post(
                &mut e,
                "/gen/4/mesh",
                r#"{"alias":"bad_m","preset":"cube","color":"not-hex"}"#
            )
            .is_err()
        );
    }

    #[test]
    fn studio_waveforms_tts_mouth_and_mesh_component_placement() {
        let mut e = Editor::new(demo().unwrap());

        // 1. TTS with mouthAlias bakes both WAV and .aivcel flipbook into pool
        let tts: serde_json::Value = serde_json::from_slice(
            &post(
                &mut e,
                "/gen/0/tts",
                r#"{"alias":"hero_say","text":"Anchor aweigh!","voice":"hero","engine":"builtin","mouthAlias":"hero_mouth"}"#,
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(tts["revision"], 1);
        assert!(e.pool.contains_key("hero_say"));
        assert!(e.pool.contains_key("hero_mouth"));
        assert!(aiv_assets::cel::is_cel(&e.pool["hero_mouth"]));

        // 2. Attach audio clip in source and verify /waveform endpoint returns normalized peaks
        let with_clip =
            e.project
                .source
                .replacen("\nEnd\n", "\n  Clip hero_say from 0ms to 800ms\nEnd\n", 1);
        let req_src: &'static str = Box::leak(with_clip.into_boxed_str());
        post(&mut e, "/edit/1", req_src).unwrap();
        let wf: serde_json::Value =
            serde_json::from_slice(&post(&mut e, "/waveform/2/64", "").unwrap()).unwrap();
        let peaks = wf["assets"]["hero_say"]["peaks"].as_array().unwrap();
        assert_eq!(peaks.len(), 64);
        assert!(
            peaks.iter().any(|v| v.as_f64().unwrap() > 0.05),
            "waveform peaks must capture non-silent TTS energy"
        );

        // 3. Import Show Bible with a 3D mesh + mesh component and place it cleanly in the scene
        let bible_json = r##"{
            "name": "ShipBible",
            "meshes": [{"id": "brig", "preset": "cube", "color": "#AA6633"}],
            "components": [{
                "id": "shipRig",
                "layers": [{
                    "id": "hull",
                    "kind": "mesh",
                    "asset": "brig",
                    "center": [0, 0],
                    "size": [220, 220],
                    "z3d": -50,
                    "rotY": 30
                }]
            }]
        }"##;
        let imp: serde_json::Value =
            serde_json::from_slice(&post(&mut e, "/library/2/import", bible_json).unwrap())
                .unwrap();
        assert_eq!(imp["imported"]["imported_meshes"], 1);
        assert!(e.pool.contains_key("brig"));

        let scene_id = e.project.movie.scenes[0].id.clone();
        let place_body: &'static str =
            Box::leak(format!(r#"{{"scene_id":"{scene_id}"}}"#).into_boxed_str());
        let placed: serde_json::Value =
            serde_json::from_slice(&post(&mut e, "/library/3/place/shipRig", place_body).unwrap())
                .unwrap();
        assert_eq!(placed["revision"], 4);
        assert!(
            e.project.source.contains("Object shipRig__hull mesh"),
            "mesh component part must emit Object <id> mesh, not invalid rect Form: mesh"
        );
    }
}
