//! Local, single-document editor. No request can name a file on the host.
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
impl Editor {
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
        let (project, plan) = aiv_compiler::story::compile_with_plan(&upload.story, |alias| {
            if let Some(encoded) = upload.files.get(alias) {
                return video::story_asset(STANDARD.decode(encoded)?);
            }
            self.pool
                .get(alias)
                .cloned()
                .context("attach an image, video or WAV with this name")
        })?;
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
        Ok(serde_json::to_vec(&json!({
            "autosave": self.autosave,
            "recover": self.recovery.as_ref().and_then(recovery::Recovery::latest).is_some(),
            "durations": durations,
            "revision": self.revision,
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
                let layout = aiv_compiler::lint::inspect_frame(p, sec);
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
            "edit" | "apply-story" => {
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
                } else {
                    let text = String::from_utf8(content(req, 16 * MIB)?)?;
                    compile_source(text, &self.pool)?
                };
                self.job = None;
                self.project = next;
                self.autosave = if self.recovery.is_some() {
                    match self.encode().and_then(|bytes| {
                        self.recovery
                            .as_mut()
                            .context("recovery")?
                            .save_bytes(&bytes)
                    }) {
                        Ok(()) => "Autosaved".into(),
                        Err(e) => format!("Autosave failed: {e}"),
                    }
                } else {
                    "Autosave unavailable".into()
                };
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
                *self = Self::with_optional(next, optional);
                self.recovery = recovery;
                self.revision = rev;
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
    let mut file = None;
    for a in args.by_ref() {
        if a == "--version" {
            println!("Omega AIV Studio {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        } else if a == "--help" || a == "-h" {
            println!("Usage: aiv-studio [--no-browser] [--version] [FILE_OR_DIR]");
            return Ok(());
        } else if a == "--no-browser" {
            launch = false
        } else if a.to_string_lossy().starts_with('-') {
            bail!("Unknown option {}", a.to_string_lossy());
        } else {
            file = Some(PathBuf::from(a))
        }
    }
    let mut editor = Editor::new(match file {
        Some(p) if p.is_dir() => aiv_compiler::compile(&p)?,
        Some(p) => aiv_compiler::open(&p)?,
        None => demo()?,
    });
    editor.recovery = recovery::Recovery::local();
    let server = Server::http("127.0.0.1:0").map_err(|e| anyhow::anyhow!("{e}"))?;
    let host = server.server_addr().to_string();
    let origin = format!("http://{host}");
    let mut key = [0; 16];
    getrandom::fill(&mut key).map_err(|e| anyhow::anyhow!("{e}"))?;
    let base = format!("/{0:032x}/", u128::from_le_bytes(key));
    let url = format!("{origin}{base}");
    println!("Omega AIV Studio  {url}\nKeep this window open. Press Ctrl+C to stop Studio.");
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
}
