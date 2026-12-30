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
    for clip in movie.scenes.iter().flat_map(|s| &s.audio) {
        if !assets.contains_key(&clip.asset) {
            let wav =
                read(&clip.asset, "wav").with_context(|| format!("missing WAV {}", clip.asset))?;
            total += wav.len();
            ensure!(total <= 128 * MIB, "asset budget exceeded");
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
            } else {
                ensure!(
                    node.span.as_ref().is_none_or(|s| s.offset == 0),
                    "only video has a source offset"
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
            let mut found = ["png", "svg", "aivmj"]
                .into_iter()
                .filter(|e| folder.join("assets").join(format!("{name}.{e}")).exists());
            let first = found.next().context("missing image or footage")?;
            ensure!(found.next().is_none(), "ambiguous image alias");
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
impl Project {
    fn parts(&self, version: &str) -> Result<Vec<(&'static str, Vec<u8>)>> {
        let m = &self.movie;
        let waves = aiv_audio::sources(m, &self.assets)?;
        let mut seen = BTreeMap::new();
        let mut assets = BTreeMap::new();
        let mut blobs = vec![];
        let mut vector = false;
        let mut video = false;
        for (name, data) in &self.assets {
            let digest = hash(data);
            let font = name.starts_with('@');
            let mime = if font {
                "font/ttf"
            } else if waves.contains_key(name) {
                "audio/wav"
            } else if aiv_assets::footage::is_video(data) {
                video = true;
                "video/x-aiv-mjpeg"
            } else if !aiv_assets::is_png(data) {
                vector = true;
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
            } else if !font {
                descriptor["size"] = json!(image_size(data)?);
                if mime == "video/x-aiv-mjpeg" {
                    descriptor["duration_ticks"] =
                        json!(aiv_assets::footage::inspect(data)?.1.to_string());
                    descriptor["fps"] = json!(30);
                }
            } else {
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
            ensure!(
                matches!(
                    version,
                    env!("CARGO_PKG_VERSION")
                        | "1.0.0-rc.16"
                        | "1.0.0-rc.15"
                        | "1.0.0-rc.14"
                        | "1.0.0-rc.13"
                        | "1.0.0-rc.12"
                        | "1.0.0-rc.11"
                        | "1.0.0-rc.10"
                        | "1.0.0-rc.9"
                        | "1.0.0-rc.8"
                        | "1.0.0-rc.7"
                        | "1.0.0-rc.6"
                        | "1.0.0-rc.5"
                        | "1.0.0-rc.4"
                        | "1.0.0-rc.3"
                        | "1.0.0-rc.2"
                        | "1.0.0-rc.1"
                        | "0.5.0-alpha"
                ) || version == "0.3.0-alpha"
                    || version == "0.4.0-alpha",
                "unsupported legacy feature"
            );
        }
        if vector {
            features.push("svg-basic");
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
                matches!(
                    version,
                    env!("CARGO_PKG_VERSION")
                        | "1.0.0-rc.16"
                        | "1.0.0-rc.15"
                        | "1.0.0-rc.14"
                        | "1.0.0-rc.13"
                        | "1.0.0-rc.12"
                        | "1.0.0-rc.11"
                        | "1.0.0-rc.10"
                        | "1.0.0-rc.9"
                        | "1.0.0-rc.8"
                        | "1.0.0-rc.7"
                        | "1.0.0-rc.6"
                        | "1.0.0-rc.5"
                        | "1.0.0-rc.4"
                        | "1.0.0-rc.3"
                        | "1.0.0-rc.2"
                ),
                "unsupported legacy vector styles"
            );
            features.push("vector-styles");
        }
        if m.scenes.iter().flat_map(|s| &s.nodes).any(|n| {
            n.parent.is_some() || n.pivot.is_some() || matches!(n.shape, aiv_ir::Shape::Group {})
        }) {
            ensure!(
                matches!(
                    version,
                    env!("CARGO_PKG_VERSION")
                        | "1.0.0-rc.16"
                        | "1.0.0-rc.15"
                        | "1.0.0-rc.14"
                        | "1.0.0-rc.13"
                        | "1.0.0-rc.12"
                        | "1.0.0-rc.11"
                        | "1.0.0-rc.10"
                        | "1.0.0-rc.9"
                        | "1.0.0-rc.8"
                        | "1.0.0-rc.7"
                        | "1.0.0-rc.6"
                        | "1.0.0-rc.5"
                        | "1.0.0-rc.4"
                ),
                "legacy version cannot use parenting"
            );
            features.push("hierarchy2d");
        }
        if video {
            features.push("mjpeg30")
        }
        if m.scenes.iter().any(|s| {
            s.transition.is_some()
                || s.nodes.iter().any(|n| n.span.is_some())
                || s.audio.iter().any(|c| c.offset.is_some())
        }) {
            features.push("timeline2")
        }
        ensure!(
            matches!(
                version,
                env!("CARGO_PKG_VERSION")
                    | "1.0.0-rc.16"
                    | "1.0.0-rc.15"
                    | "1.0.0-rc.14"
                    | "1.0.0-rc.13"
                    | "1.0.0-rc.12"
                    | "1.0.0-rc.11"
                    | "1.0.0-rc.10"
                    | "1.0.0-rc.9"
                    | "1.0.0-rc.8"
                    | "1.0.0-rc.7"
                    | "1.0.0-rc.6"
                    | "1.0.0-rc.5"
                    | "1.0.0-rc.4"
                    | "1.0.0-rc.3"
                    | "1.0.0-rc.2"
                    | "1.0.0-rc.1"
                    | "0.5.0-alpha"
            ) || (!video && !features.contains(&"timeline2")),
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
                matches!(
                    version,
                    env!("CARGO_PKG_VERSION")
                        | "1.0.0-rc.16"
                        | "1.0.0-rc.15"
                        | "1.0.0-rc.14"
                        | "1.0.0-rc.13"
                        | "1.0.0-rc.12"
                        | "1.0.0-rc.11"
                        | "1.0.0-rc.10"
                        | "1.0.0-rc.9"
                        | "1.0.0-rc.8"
                        | "1.0.0-rc.7"
                ),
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
                matches!(
                    version,
                    env!("CARGO_PKG_VERSION")
                        | "1.0.0-rc.16"
                        | "1.0.0-rc.15"
                        | "1.0.0-rc.14"
                        | "1.0.0-rc.13"
                        | "1.0.0-rc.12"
                        | "1.0.0-rc.11"
                        | "1.0.0-rc.10"
                        | "1.0.0-rc.9"
                        | "1.0.0-rc.8"
                ),
                "legacy version cannot use composite2d"
            );
            features.push("composite2d");
        }
        if m.scenes
            .iter()
            .flat_map(|s| &s.audio)
            .any(|a| a.mix.is_some())
        {
            ensure!(
                matches!(
                    version,
                    env!("CARGO_PKG_VERSION")
                        | "1.0.0-rc.16"
                        | "1.0.0-rc.15"
                        | "1.0.0-rc.14"
                        | "1.0.0-rc.13"
                        | "1.0.0-rc.12"
                        | "1.0.0-rc.11"
                        | "1.0.0-rc.10"
                        | "1.0.0-rc.9"
                ),
                "legacy version cannot use mix_audio"
            );
            features.push("mix_audio");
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
}
/// Alpha accepts the canonical output of this compiler. Rebuild semantic data
/// from inert source so that stale or forged instructions cannot reach rendering.
pub fn open(path: &Path) -> Result<Project> {
    let mut doc = Document::open(path)?;
    let manifest: Value = serde_json::from_slice(&doc.kind("MANF")?)?;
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
                        | "mjpeg30"
                        | "timeline2"
                        | "hierarchy2d"
                        | "effects2d"
                        | "composite2d"
                        | "mix_audio"
                        | "vector-styles"
                )
            ))),
        "unsupported feature set"
    );
    let source = String::from_utf8(doc.kind("SRCE")?)?;
    let movie = aiv_language::parse(&source)?;
    let assets = load_assets(&movie, |n, _| {
        doc.read(
            manifest["assets"][n]["chunks"][0]
                .as_str()
                .context("missing reference")?,
        )
    })?;
    let project = Project {
        source,
        movie,
        assets,
    };
    let version = manifest["build"]["compiler"]
        .as_str()
        .context("missing compiler version")?;
    ensure!(
        matches!(
            version,
            env!("CARGO_PKG_VERSION")
                | "1.0.0-rc.16"
                | "1.0.0-rc.15"
                | "1.0.0-rc.14"
                | "1.0.0-rc.13"
                | "1.0.0-rc.12"
                | "1.0.0-rc.11"
                | "1.0.0-rc.10"
                | "1.0.0-rc.9"
                | "1.0.0-rc.8"
                | "1.0.0-rc.7"
                | "1.0.0-rc.6"
                | "1.0.0-rc.5"
                | "1.0.0-rc.4"
                | "1.0.0-rc.3"
                | "1.0.0-rc.2"
                | "1.0.0-rc.1"
                | "0.5.0-alpha"
        ) || version == "0.3.0-alpha"
            || version == "0.4.0-alpha"
            || version == "0.2.0-alpha"
            || (version == "0.1.0-alpha" && !aiv_audio::has_audio(&project.movie)),
        "unsupported compiler version"
    );
    let parts = project.parts(version)?;
    for (i, (kind, bytes)) in parts.iter().enumerate() {
        let id = (i + 1).to_string();
        ensure!(
            doc.entries().iter().any(|e| e.id == id && e.kind == *kind) && doc.read(&id)? == *bytes,
            "stale or invalid {kind}"
        );
    }
    for e in doc.entries() {
        ensure!(
            e.flags == 0 || e.id.parse::<usize>()? <= parts.len(),
            "unexpected critical chunk"
        )
    }
    doc.verify()?;
    Ok(project)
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
            aiv_ir::Shape::Image { .. } | aiv_ir::Shape::Group {}
        ),
        "image has no color"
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
