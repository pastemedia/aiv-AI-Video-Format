pub mod lint;
pub mod notes;
pub mod patch;
pub mod story;
use aiv_assets::{Assets, image_size, resolve};
use aiv_container::{Document, MIB, hash, pack};
use aiv_ir::Movie;
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json, to_vec};
use std::{collections::BTreeMap, io::Read, path::Path};
pub struct Project {
    pub source: String,
    pub movie: Movie,
    pub assets: Assets,
}
pub fn bounded(path: &Path, max: usize) -> Result<Vec<u8>> {
    let mut data = vec![];
    std::fs::File::open(path)?
        .take(max as u64 + 1)
        .read_to_end(&mut data)?;
    ensure!(data.len() <= max, "file budget exceeded");
    Ok(data)
}
fn load_assets(
    movie: &Movie,
    mut read: impl FnMut(&str, &str) -> Result<Vec<u8>>,
) -> Result<Assets> {
    let mut assets = resolve(movie, |n| read(n, "png"))?;
    let mut total: usize = assets.values().map(Vec::len).sum();
    for clip in movie
        .audio
        .iter()
        .chain(movie.scenes.iter().flat_map(|s| &s.audio))
    {
        if !assets.contains_key(&clip.asset) {
            let wav =
                read(&clip.asset, "wav").with_context(|| format!("missing WAV {}", clip.asset))?;
            total += wav.len();
            ensure!(total <= 384 * MIB, "asset budget exceeded");
            assets.insert(clip.asset.clone(), wav);
        }
    }
    for scene in &movie.scenes {
        for node in &scene.nodes {
            let data = if let aiv_ir::Shape::Image { asset, .. } = &node.shape {
                Some(&assets[asset])
            } else {
                None
            };
            if let Some(b) = data.filter(|b| aiv_assets::footage::is_video(b)) {
                let duration = aiv_assets::footage::inspect(b)?.1;
                let need = node
                    .span
                    .as_ref()
                    .map_or(scene.end - scene.start, |s| s.end - s.start + s.offset);
                ensure!(need <= duration, "video span exceeds footage");
            } else if let Some(b) = data.filter(|b| aiv_assets::cel::is_cel(b)) {
                let info = aiv_assets::cel::inspect(b)?;
                let need = node
                    .span
                    .as_ref()
                    .map_or(scene.end - scene.start, |s| s.end - s.start + s.offset);
                ensure!(
                    info.looping || need <= info.duration_ticks,
                    "cel span exceeds sequence"
                );
            } else {
                ensure!(
                    node.span.as_ref().is_none_or(|s| s.offset == 0),
                    "only video or cel has a source offset"
                )
            }
        }
    }
    aiv_audio::sources(movie, &assets)?;
    Ok(assets)
}
pub fn compile(folder: &Path) -> Result<Project> {
    let source = String::from_utf8(bounded(&folder.join("video.txt"), 16 * MIB)?)?;
    let movie = aiv_language::parse(&source)?;
    let assets = load_assets(&movie, |name, ext| {
        let ext = if ext == "png" {
            let mut found = ["png", "svg", "aivmj", "aivcel", "aivmesh", "ttf", "otf"]
                .into_iter()
                .filter(|e| folder.join("assets").join(format!("{name}.{e}")).exists());
            let first = found
                .next()
                .context("missing image, mesh, font or footage")?;
            ensure!(found.next().is_none(), "ambiguous asset alias");
            first
        } else {
            ext
        };
        let p = folder
            .join("assets")
            .join(format!("{name}.{ext}"))
            .canonicalize()?;
        ensure!(p.starts_with(folder.canonicalize()?), "external asset");
        bounded(&p, 64 * MIB)
    })?;
    Ok(Project {
        source,
        movie,
        assets,
    })
}
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Release {
    Alpha(u8),
    Rc(u8),
}
impl Release {
    fn parse(version: &str) -> Result<Self> {
        for n in 1..=5 {
            if version == format!("0.{n}.0-alpha") {
                return Ok(Self::Alpha(n));
            }
        }
        for n in 1..=56 {
            if version == format!("1.0.0-rc.{n}") {
                return Ok(Self::Rc(n));
            }
        }
        anyhow::bail!("unsupported compiler version {version}")
    }
}
impl Project {
    fn parts(&self, version: &str) -> Result<Vec<(&'static str, Vec<u8>)>> {
        let release = Release::parse(version)?;
        let m = &self.movie;
        ensure!(
            release != Release::Alpha(1) || !aiv_audio::has_audio(m),
            "unsupported compiler version"
        );
        let waves = aiv_audio::sources(m, &self.assets)?;
        let mut seen = BTreeMap::new();
        let mut assets = BTreeMap::new();
        let mut blobs = vec![];
        let mut vector = false;
        let mut rich_vector = false;
        let mut video = false;
        let mut cel = false;
        let mut mesh = false;
        for (name, data) in &self.assets {
            let digest = hash(data);
            let builtin_font = name.starts_with('@');
            let font = builtin_font || aiv_assets::is_font(data);
            let mime = if font {
                "font/ttf"
            } else if waves.contains_key(name) {
                "audio/wav"
            } else if aiv_assets::mesh::is_mesh(data) {
                mesh = true;
                "model/x-aiv-mesh"
            } else if aiv_assets::footage::is_video(data) {
                video = true;
                "video/x-aiv-mjpeg"
            } else if aiv_assets::cel::is_cel(data) {
                cel = true;
                "video/x-aiv-cel"
            } else if !aiv_assets::is_png(data) {
                vector = true;
                if aiv_assets::svg_uses_rich_defs(data) {
                    rich_vector = true;
                }
                "image/svg+xml"
            } else {
                "image/png"
            };
            let id = seen.entry((mime, digest.clone())).or_insert_with(|| {
                blobs.push(("ASST", data.clone()));
                (4 + blobs.len()).to_string()
            });
            let mut descriptor =
                json!({"mime":mime,"chunks":[id],"sha256":digest,"bytes":data.len().to_string()});
            if let Some(w) = waves.get(name) {
                descriptor["channels"] = json!(w.channels);
                descriptor["sample_rate"] = json!(48000);
                descriptor["duration_ticks"] = json!(w.frames().to_string());
            } else if mime == "model/x-aiv-mesh" {
                let info = aiv_assets::mesh::inspect(data)?;
                descriptor["vertices"] = json!(info.vertices);
                descriptor["triangles"] = json!(info.triangles);
                descriptor["materials"] = json!(info.materials);
            } else if !font {
                descriptor["size"] = json!(image_size(data)?);
                if mime == "video/x-aiv-mjpeg" {
                    descriptor["duration_ticks"] =
                        json!(aiv_assets::footage::inspect(data)?.1.to_string());
                    descriptor["fps"] = json!(30);
                } else if mime == "video/x-aiv-cel" {
                    let info = aiv_assets::cel::inspect(data)?;
                    descriptor["duration_ticks"] = json!(info.duration_ticks.to_string());
                    descriptor["fps"] = json!(info.fps);
                    descriptor["frames"] = json!(info.frames);
                    if info.looping {
                        descriptor["loop"] = json!(true);
                    }
                }
            } else if builtin_font {
                descriptor["license"] = json!("OFL-1.1")
            }
            assets.insert(name, descriptor);
        }
        let build = json!({"compiler":version,"source_sha256":hash(self.source.as_bytes()),"assets_sha256":hash(&to_vec(&assets)?)});
        let mut features = if waves.is_empty() {
            vec!["omega-2d-alpha1"]
        } else {
            vec!["omega-2d-alpha1", "pcm_audio"]
        };
        let animated = m
            .scenes
            .iter()
            .flat_map(|s| &s.nodes)
            .any(|n| !n.tracks.is_empty());
        if animated || vector {
            ensure!(release >= Release::Alpha(3), "unsupported legacy feature");
        }
        if vector {
            features.push("svg-basic");
        }
        if rich_vector {
            ensure!(
                release >= Release::Rc(56),
                "legacy version cannot use svg-rich"
            );
            features.push("svg-rich");
        }
        if animated {
            features.push("transform2d");
        }
        if m.scenes
            .iter()
            .flat_map(|s| &s.nodes)
            .any(|n| n.form.is_some() || n.gradient.is_some())
        {
            ensure!(
                release >= Release::Rc(2),
                "unsupported legacy vector styles"
            );
            features.push("vector-styles");
        }
        if m.scenes.iter().flat_map(|s| &s.nodes).any(|n| {
            n.parent.is_some() || n.pivot.is_some() || matches!(n.shape, aiv_ir::Shape::Group {})
        }) {
            ensure!(
                release >= Release::Rc(4),
                "legacy version cannot use parenting"
            );
            features.push("hierarchy2d");
        }
        if video {
            features.push("mjpeg30")
        }
        if cel {
            ensure!(
                release >= Release::Rc(56),
                "legacy version cannot use cel_alpha"
            );
            features.push("cel_alpha");
        }
        if m.scenes.iter().any(|s| {
            s.transition.is_some()
                || s.nodes.iter().any(|n| n.span.is_some())
                || s.audio.iter().any(|c| c.offset.is_some())
        }) {
            features.push("timeline2")
        }
        ensure!(
            release >= Release::Alpha(5) || (!video && !features.contains(&"timeline2")),
            "unsupported legacy timeline"
        );
        if m.scenes.iter().any(|s| {
            s.transition
                .as_ref()
                .is_some_and(|t| !matches!(t.kind.as_str(), "wipe" | "dissolve"))
                || s.nodes
                    .iter()
                    .any(|n| n.shadow.is_some() || n.form.as_deref() == Some("light"))
        }) {
            ensure!(
                release >= Release::Rc(7),
                "legacy version cannot use effects2d"
            );
            features.push("effects2d");
        }
        if m.scenes.iter().any(|s| {
            s.grade.is_some()
                || s.nodes.iter().any(|n| {
                    n.typography.is_some()
                        || n.mask.is_some()
                        || n.clip.is_some()
                        || n.blend.is_some()
                })
        }) {
            ensure!(
                release >= Release::Rc(8),
                "legacy version cannot use composite2d"
            );
            features.push("composite2d");
        }
        if m.scenes
            .iter()
            .flat_map(|s| &s.audio)
            .chain(m.audio.iter())
            .any(|a| a.mix.is_some())
        {
            ensure!(
                release >= Release::Rc(9),
                "legacy version cannot use mix_audio"
            );
            features.push("mix_audio");
        }
        if m.scenes.iter().flat_map(|s| &s.nodes).any(|n| {
            n.step_frames.is_some()
                || n.moves.iter().any(|mv| mv.ease.is_some())
                || n.tracks.iter().any(|(k, tr)| {
                    matches!(k.as_str(), "scale_x" | "scale_y" | "shear_x" | "shear_y")
                        || tr.keys.iter().any(|key| key.ease.is_some())
                })
        }) {
            ensure!(
                release >= Release::Rc(56),
                "legacy version cannot use motion2d"
            );
            features.push("motion2d");
        }
        if m.scenes.iter().any(|s| {
            s.grade.as_ref().is_some_and(aiv_ir::Grade::uses_cinema)
                || s.nodes.iter().any(|n| {
                    n.composite
                        || n.fx.is_some()
                        || n.tracks.contains_key("blur")
                        || matches!(
                            n.blend.as_deref(),
                            Some(
                                "soft-light" | "hard-light" | "darken" | "lighten" | "color-dodge"
                            )
                        )
                })
        }) {
            ensure!(
                release >= Release::Rc(56),
                "legacy version cannot use precomp2d"
            );
            features.push("precomp2d");
        }
        if !m.audio.is_empty()
            || m.scenes
                .iter()
                .flat_map(|s| &s.audio)
                .chain(m.audio.iter())
                .any(|c| c.mix.as_ref().is_some_and(aiv_ir::Mix::uses_dsp))
        {
            ensure!(
                release >= Release::Rc(56),
                "legacy version cannot use movie_audio"
            );
            features.push("movie_audio");
        }
        if m.scenes.iter().any(|s| {
            s.camera3d.is_some()
                || s.nodes.iter().any(|n| {
                    n.tracks.contains_key("z")
                        || n.tracks.contains_key("rot_x")
                        || n.tracks.contains_key("rot_y")
                })
        }) {
            ensure!(
                release >= Release::Rc(56),
                "legacy version cannot use camera3d"
            );
            features.push("camera3d");
        }
        if mesh {
            ensure!(
                release >= Release::Rc(56),
                "legacy version cannot use mesh3d"
            );
            features.push("mesh3d");
        }
        let manifest = json!({"format":"AIV","version":"1.0","state":"published","profile":"core2d","title":m.title,"required_features":features,"timebase":{"numerator":1,"denominator":48000},"fps":{"numerator":m.fps[0],"denominator":m.fps[1]},"duration_ticks":m.duration.to_string(),"canvas":{"width":m.size[0],"height":m.size[1],"color":"srgb"},"source_chunk":"2","ir_chunk":"3","time_map_chunk":"4","assets":assets,"build":build});
        let map: Vec<_> = m
            .scenes
            .iter()
            .map(|s| json!({"id":s.id,"start":s.start.to_string(),"end":s.end.to_string()}))
            .collect();
        let mut parts = vec![
            ("MANF", to_vec(&manifest)?),
            ("SRCE", self.source.as_bytes().to_vec()),
            (
                "IRJS",
                to_vec(&json!({"ir_version":1,"build":build,"movie":m}))?,
            ),
            ("TMAP", to_vec(&map)?),
        ];
        parts.extend(blobs);
        Ok(parts)
    }
    pub fn encode(&self) -> Result<Vec<u8>> {
        pack(&self.parts(env!("CARGO_PKG_VERSION"))?)
    }
    pub fn encode_with_options(&self, level: i32, optional: &[(&str, Vec<u8>)]) -> Result<Vec<u8>> {
        for (kind, data) in optional {
            validate_optional(kind, data)?;
        }
        aiv_container::pack_with_options(&self.parts(env!("CARGO_PKG_VERSION"))?, optional, level)
    }
}
pub fn validate_optional(kind: &str, data: &[u8]) -> Result<()> {
    match kind {
        "POST" => {
            ensure!(aiv_assets::is_png(data), "POST chunk must be a PNG image");
            aiv_assets::validate_image(data)?;
        }
        "PROV" => {
            ensure!(data.len() <= MIB, "PROV chunk budget exceeded");
            let v: Value = serde_json::from_slice(data).context("PROV chunk must be valid JSON")?;
            ensure!(v.is_object(), "PROV chunk must be a JSON object");
        }
        _ => {}
    }
    Ok(())
}
/// Read all non-critical extension chunks (such as POST or PROV) from a verified container.
pub fn optional_chunks(path: &Path) -> Result<Vec<(String, Vec<u8>)>> {
    let mut doc = Document::open(path)?;
    let ids: Vec<(String, String)> = doc
        .entries()
        .iter()
        .filter(|e| e.flags == 0)
        .map(|e| (e.kind.clone(), e.id.clone()))
        .collect();
    let mut out = Vec::with_capacity(ids.len());
    for (kind, id) in ids {
        let data = doc.read(&id)?;
        validate_optional(&kind, &data)?;
        out.push((kind, data));
    }
    Ok(out)
}
/// Alpha accepts the canonical output of this compiler. Rebuild semantic data
/// from inert source so that stale or forged instructions cannot reach rendering.
pub fn open(path: &Path) -> Result<Project> {
    Ok(check(path, false)?.project)
}
pub struct CheckedProject {
    pub project: Project,
    pub compiler: String,
    pub features: Value,
    pub rebuilt: Vec<String>,
    pub warnings: Vec<aiv_language::Diagnostic>,
}
/// Recovery only tolerates damage to derived payloads. Always verify source,
/// manifest, asset references and container structure before returning.
pub fn check(path: &Path, recover: bool) -> Result<CheckedProject> {
    let mut doc = Document::open(path)?;
    let original = doc.kind("MANF")?;
    let manifest: Value = serde_json::from_slice(&original)?;
    ensure!(
        manifest["required_features"]
            .as_array()
            .is_some_and(|a| a.iter().all(|x| matches!(
                x.as_str(),
                Some(
                    "omega-2d-alpha1"
                        | "pcm_audio"
                        | "transform2d"
                        | "svg-basic"
                        | "svg-rich"
                        | "mjpeg30"
                        | "cel_alpha"
                        | "timeline2"
                        | "hierarchy2d"
                        | "effects2d"
                        | "composite2d"
                        | "mix_audio"
                        | "vector-styles"
                        | "motion2d"
                        | "precomp2d"
                        | "movie_audio"
                        | "camera3d"
                        | "mesh3d"
                )
            ))),
        "unsupported feature set"
    );
    let source = String::from_utf8(doc.kind("SRCE")?)?;
    let report = aiv_language::parse_with_diagnostics(&source).map_err(anyhow::Error::new)?;
    let movie = report.movie;
    let warnings = report.warnings;
    let mut loaded = std::collections::BTreeSet::new();
    let assets = load_assets(&movie, |n, _| {
        let id = manifest["assets"][n]["chunks"][0]
            .as_str()
            .context("missing reference")?;
        loaded.insert(id);
        doc.read(id)
    })?;
    let project = Project {
        source,
        movie,
        assets,
    };
    let version = manifest["build"]["compiler"]
        .as_str()
        .context("missing compiler version")?;
    let parts = project.parts(version)?;
    let mut rebuilt = Vec::new();
    for (i, (kind, bytes)) in parts.iter().enumerate() {
        let id = (i + 1).to_string();
        ensure!(
            doc.entry(&id).is_some_and(|e| e.kind == *kind),
            "missing or misplaced {kind}"
        );
        // The canonical manifest binds every loaded asset to its ID and digest.
        match *kind {
            "MANF" => ensure!(original == *bytes, "stale or invalid MANF"),
            "SRCE" => continue,
            // Fonts resolved locally still need their embedded payload checked.
            "ASST" if loaded.contains(id.as_str()) => continue,
            "IRJS" | "TMAP" if recover => {
                if !doc.read(&id).is_ok_and(|data| data == *bytes) {
                    rebuilt.push(kind.to_string())
                }
            }
            _ => ensure!(doc.read(&id)? == *bytes, "stale or invalid {kind}"),
        }
    }
    let mut seen_known_opt = std::collections::BTreeSet::new();
    for i in 0..doc.entries().len() {
        let e = &doc.entries()[i];
        if !(1..=parts.len()).contains(&e.id.parse::<usize>()?) {
            ensure!(e.flags == 0, "unexpected critical chunk");
            ensure!(!recover, "repair would discard extension chunks");
            let kind = e.kind.clone();
            let id = e.id.clone();
            let data = doc.read(&id)?;
            if matches!(kind.as_str(), "POST" | "PROV") {
                ensure!(
                    seen_known_opt.insert(kind.clone()),
                    "duplicate optional chunk {kind}"
                );
                validate_optional(&kind, &data)?;
            }
        }
    }
    Ok(CheckedProject {
        project,
        compiler: version.into(),
        features: manifest["required_features"].clone(),
        rebuilt,
        warnings,
    })
}

/// The first patch operation changes a single explicit color token.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ColorPatch {
    pub version: u32,
    pub source_sha256: String,
    pub scene: String,
    pub object: String,
    pub color: String,
}
pub fn edit(mut p: Project, patch: ColorPatch) -> Result<Project> {
    ensure!(
        patch.version == 1 && patch.source_sha256 == hash(p.source.as_bytes()),
        "patch conflict or version mismatch"
    );
    ensure!(
        patch.color.len() == 7
            && patch.color.starts_with('#')
            && patch.color[1..].bytes().all(|x| x.is_ascii_hexdigit()),
        "expected #RRGGBB"
    );
    let node = p
        .movie
        .scenes
        .iter()
        .find(|s| s.id == patch.scene)
        .and_then(|s| s.nodes.iter().find(|n| n.id == patch.object))
        .context("unknown patch target")?;
    ensure!(
        !matches!(
            node.shape,
            aiv_ir::Shape::Image { .. } | aiv_ir::Shape::Mesh { .. } | aiv_ir::Shape::Group {}
        ),
        "image or mesh has no color"
    );
    let mut offset = 0;
    for (i, line) in p.source.split_inclusive('\n').enumerate() {
        if i >= node.line
            && let Some((key, _)) = line.split_once(':')
            && key.trim().eq_ignore_ascii_case("color")
        {
            let start = offset + line.find('#').context("color token")?;
            p.source.replace_range(start..start + 7, &patch.color);
            p.movie = aiv_language::parse(&p.source)?;
            return Ok(p);
        }
        offset += line.len();
    }
    anyhow::bail!("missing color property")
}

/// Build an editable document using only a supplied pool of local, encoded assets.
/// Unreferenced assets remain available to undo but are omitted from publication.
pub fn compile_source(source: String, pool: &Assets) -> Result<Project> {
    let movie = aiv_language::parse(&source)?;
    let assets = load_assets(&movie, |name, _| {
        pool.get(name).cloned().context("unresolved asset alias")
    })?;
    Ok(Project {
        source,
        movie,
        assets,
    })
}

#[cfg(test)]
mod compatibility {
    use super::*;
    #[test]
    fn canonical_versions_and_feature_boundaries() {
        for v in [
            "1.0.0-rc.0",
            "1.0.0-rc.01",
            "1.0.0-rc.57",
            "0.6.0-alpha",
            "1.0.0",
        ] {
            assert!(Release::parse(v).is_err());
        }
        assert!(Release::parse("1.0.0-rc.55").is_ok());
        assert!(Release::parse("1.0.0-rc.56").is_ok());
        let p = open(Path::new("../../examples/output/focus.aiv")).unwrap();
        assert!(p.parts("0.2.0-alpha").is_err());
        assert!(p.parts("1.0.0-rc.7").is_err());
        assert!(p.parts("1.0.0-rc.8").is_ok());
        assert!(p.parts(env!("CARGO_PKG_VERSION")).is_ok());
    }
}
