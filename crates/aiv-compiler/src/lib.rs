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
pub fn compile(folder: &Path) -> Result<Project> {
    let source = String::from_utf8(bounded(&folder.join("video.txt"), 16 * MIB)?)?;
    let movie = aiv_language::parse(&source)?;
    let assets = resolve(&movie, |name| {
        let p = folder
            .join("assets")
            .join(format!("{name}.png"))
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
    fn parts(&self) -> Result<Vec<(&'static str, Vec<u8>)>> {
        let m = &self.movie;
        let mut seen = BTreeMap::new();
        let mut assets = BTreeMap::new();
        let mut blobs = vec![];
        for (name, data) in &self.assets {
            let digest = hash(data);
            let font = name.starts_with('@');
            let id = seen.entry((font, digest.clone())).or_insert_with(|| {
                blobs.push(("ASST", data.clone()));
                (4 + blobs.len()).to_string()
            });
            let mut descriptor = json!({"mime":if font{"font/ttf"}else{"image/png"},"chunks":[id],"sha256":digest,"bytes":data.len().to_string()});
            if !font {
                descriptor["size"] = json!(image_size(data)?)
            } else {
                descriptor["license"] = json!("OFL-1.1")
            }
            assets.insert(name, descriptor);
        }
        let build = json!({"compiler":env!("CARGO_PKG_VERSION"),"source_sha256":hash(self.source.as_bytes()),"assets_sha256":hash(&to_vec(&assets)?)});
        let manifest = json!({"format":"AIV","version":"1.0","state":"published","profile":"core2d","title":m.title,"required_features":["omega-2d-alpha1"],"timebase":{"numerator":1,"denominator":48000},"fps":{"numerator":m.fps[0],"denominator":m.fps[1]},"duration_ticks":m.duration.to_string(),"canvas":{"width":m.size[0],"height":m.size[1],"color":"srgb"},"source_chunk":"2","ir_chunk":"3","time_map_chunk":"4","assets":assets,"build":build});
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
        pack(&self.parts()?)
    }
}
/// Alpha accepts the canonical output of this compiler. Rebuild semantic data
/// from inert source so that stale or forged instructions cannot reach rendering.
pub fn open(path: &Path) -> Result<Project> {
    let mut doc = Document::open(path)?;
    let manifest: Value = serde_json::from_slice(&doc.kind("MANF")?)?;
    ensure!(
        manifest["required_features"] == json!(["omega-2d-alpha1"]),
        "unsupported feature set"
    );
    let source = String::from_utf8(doc.kind("SRCE")?)?;
    let movie = aiv_language::parse(&source)?;
    let assets = resolve(&movie, |n| {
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
    let parts = project.parts()?;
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
        !matches!(node.shape, aiv_ir::Shape::Image { .. }),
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
