//! Storyboard JSON integration for Phases A–E:
//! - Phase A: Native `camera3d` scene tracks (`Camera3D:` + `Cam3D`)
//! - Phase B: Deterministic `cloth` & `fluidFx` baking to `.aivcel`
//! - Phase C: Native toon-shaded 3D `meshes` baking to `.aivmesh`
//! - Phase D: Built-in `sfx` & BPM-locked `music` synthesis to 48 kHz WAV
//! - Phase E: Built-in `tts` synthesis + automatic anime mouth `lipSync` tracks
use super::{Story, ms, num, sim, valid_ease};
use aiv_assets::Assets;
use aiv_audio::tts::VisemeCue;
use anyhow::{Context, Result, bail, ensure};
use serde::Deserialize;
use std::{collections::BTreeMap, fmt::Write};

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Camera3DDef {
    pub fov: Option<f64>,
    pub pos: Option<[f64; 3]>,
    pub rot: Option<[f64; 3]>,
    #[serde(rename = "dofFocus")]
    pub dof_focus: Option<f64>,
    #[serde(rename = "dofStrength")]
    pub dof_strength: Option<f64>,
    #[serde(default)]
    pub keys: Vec<Camera3DKey>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Camera3DKey {
    pub at: f64,
    pub pos: Option<[f64; 3]>,
    pub rot: Option<[f64; 3]>,
    pub fov: Option<f64>,
    #[serde(rename = "dofFocus")]
    pub dof_focus: Option<f64>,
    #[serde(rename = "dofStrength")]
    pub dof_strength: Option<f64>,
    pub ease: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct MeshDef {
    pub id: String,
    pub preset: Option<String>,
    pub obj: Option<String>,
    pub color: Option<String>,
    pub accent: Option<String>,
    #[serde(rename = "outlineWidth")]
    pub outline_width: Option<f64>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SfxDef {
    pub id: String,
    pub preset: String,
    pub duration: Option<f64>,
    #[serde(default = "default_one")]
    pub pitch: f64,
    #[serde(default = "default_seed")]
    pub seed: u64,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct MusicDef {
    pub id: String,
    pub mood: String,
    pub bpm: Option<f64>,
    #[serde(default = "default_music_dur")]
    pub duration: f64,
    #[serde(default = "default_seed")]
    pub seed: u64,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct TtsDef {
    pub id: String,
    pub text: String,
    #[serde(default = "default_voice")]
    pub voice: String,
    #[serde(default = "default_engine")]
    pub engine: String,
    #[serde(default = "default_one")]
    pub rate: f64,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct LipSyncDef {
    pub tts: String,
    #[serde(default)]
    pub at: f64,
}

fn default_one() -> f64 {
    1.0
}
fn default_seed() -> u64 {
    1
}
fn default_music_dur() -> f64 {
    8.0
}
fn default_voice() -> String {
    "hero".into()
}
fn default_engine() -> String {
    "builtin".into()
}

fn parse_rgb(hex: &str) -> Result<[u8; 3]> {
    let s = hex.trim();
    ensure!(
        s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|b| b.is_ascii_hexdigit()),
        "expected #RRGGBB color, got '{hex}'"
    );
    Ok([
        u8::from_str_radix(&s[1..3], 16)?,
        u8::from_str_radix(&s[3..5], 16)?,
        u8::from_str_radix(&s[5..7], 16)?,
    ])
}

/// Pre-synthesize SFX, Music, TTS (with viseme table), Cloth/FluidFx simulations, and 3D Meshes
/// before `source()` expands scenes and audio cues.
pub(super) fn prepare_generated_assets(
    story: &mut Story,
    voices: &mut Assets,
) -> Result<BTreeMap<String, Vec<VisemeCue>>> {
    let mut viseme_map = BTreeMap::new();

    // Phase D: Built-in Procedural Anime SFX
    ensure!(story.sfx.len() <= 64, "maximum 64 procedural sfx per story");
    for (i, s) in story.sfx.iter().enumerate() {
        let alias = aiv_language::id(&s.id).with_context(|| format!("sfx[{i}].id"))?;
        ensure!(
            alias.len() <= 64 && !story.generated.contains_key(&alias),
            "sfx[{i}] duplicate or oversized alias '{alias}'"
        );
        let wav = aiv_audio::synth::render_sfx(&s.preset, s.duration, s.pitch, s.seed)
            .with_context(|| format!("sfx[{i}] ({alias})"))?;
        voices.insert(alias.clone(), wav.clone());
        story.generated.insert(alias, wav);
    }

    // Phase D: Built-in BPM-Locked Anime Music
    ensure!(
        story.music.len() <= 16,
        "maximum 16 procedural music tracks"
    );
    let story_bpm = story.bpm.unwrap_or(128.0);
    for (i, m) in story.music.iter().enumerate() {
        let alias = aiv_language::id(&m.id).with_context(|| format!("music[{i}].id"))?;
        ensure!(
            alias.len() <= 64 && !story.generated.contains_key(&alias),
            "music[{i}] duplicate or oversized alias '{alias}'"
        );
        let wav =
            aiv_audio::synth::render_music(&m.mood, m.bpm.unwrap_or(story_bpm), m.duration, m.seed)
                .with_context(|| format!("music[{i}] ({alias})"))?;
        voices.insert(alias.clone(), wav.clone());
        story.generated.insert(alias, wav);
    }

    // Phase E: Built-in TTS + Automatic Visemes
    ensure!(story.tts.len() <= 64, "maximum 64 TTS lines per story");
    for (i, t) in story.tts.iter().enumerate() {
        let alias = aiv_language::id(&t.id).with_context(|| format!("tts[{i}].id"))?;
        ensure!(
            alias.len() <= 64 && !story.generated.contains_key(&alias),
            "tts[{i}] duplicate or oversized alias '{alias}'"
        );
        let res = aiv_audio::tts::synthesize(&t.text, &t.voice, &t.engine, t.rate)
            .with_context(|| format!("tts[{i}] ({alias})"))?;
        viseme_map.insert(alias.clone(), res.visemes);
        voices.insert(alias.clone(), res.wav.clone());
        story.generated.insert(alias, res.wav);
    }

    // Phase B: Deterministic Cloth Simulations (.aivcel)
    ensure!(story.cloth.len() <= 16, "maximum 16 cloth simulations");
    for (i, c) in story.cloth.iter().enumerate() {
        let alias = aiv_language::id(&c.id).with_context(|| format!("cloth[{i}].id"))?;
        ensure!(
            alias.len() <= 64 && !story.generated.contains_key(&alias),
            "cloth[{i}] duplicate or oversized alias '{alias}'"
        );
        let cel = sim::bake_cloth(c).with_context(|| format!("cloth[{i}] ({alias})"))?;
        story.generated.insert(alias, cel);
    }

    // Phase B: Deterministic Anime Fluid / Particle FX (.aivcel)
    ensure!(story.fluid_fx.len() <= 16, "maximum 16 fluidFx simulations");
    for (i, fx) in story.fluid_fx.iter().enumerate() {
        let alias = aiv_language::id(&fx.id).with_context(|| format!("fluidFx[{i}].id"))?;
        ensure!(
            alias.len() <= 64 && !story.generated.contains_key(&alias),
            "fluidFx[{i}] duplicate or oversized alias '{alias}'"
        );
        let cel = sim::bake_fluid_fx(fx).with_context(|| format!("fluidFx[{i}] ({alias})"))?;
        story.generated.insert(alias, cel);
    }

    // Phase C: Native Toon-Shaded 3D Meshes (.aivmesh)
    ensure!(story.meshes.len() <= 32, "maximum 32 inline 3D meshes");
    for (i, mesh_def) in story.meshes.iter().enumerate() {
        let alias = aiv_language::id(&mesh_def.id).with_context(|| format!("meshes[{i}].id"))?;
        ensure!(
            alias.len() <= 64 && !story.generated.contains_key(&alias),
            "meshes[{i}] duplicate or oversized alias '{alias}'"
        );
        let primary = mesh_def.color.as_deref().map(parse_rgb).transpose()?;
        let accent = mesh_def.accent.as_deref().map(parse_rgb).transpose()?;
        let mut data = match (mesh_def.preset.as_deref(), mesh_def.obj.as_deref()) {
            (Some(p), None) => aiv_assets::mesh::preset(p, primary, accent)
                .with_context(|| format!("meshes[{i}] preset '{p}'"))?,
            (None, Some(obj)) => {
                let mat = aiv_assets::mesh::material_from_rgb(
                    primary.unwrap_or([220, 198, 168]),
                    mesh_def.outline_width.unwrap_or(2.0) as f32,
                    false,
                );
                aiv_assets::mesh::parse_obj(obj, mat)
                    .with_context(|| format!("meshes[{i}] obj '{alias}'"))?
            }
            _ => bail!("meshes[{i}] supply exactly one of preset or obj"),
        };
        if let Some(ow) = mesh_def.outline_width {
            ensure!((0.0..=16.0).contains(&ow), "outlineWidth must be 0..=16");
            for m in &mut data.materials {
                m.outline_width = ow as f32;
            }
        }
        let encoded = aiv_assets::mesh::encode(&data)?;
        story.generated.insert(alias, encoded);
    }

    Ok(viseme_map)
}

/// Emit `Camera3D: {...}` and `Cam3D <prop> from ...` lines for a scene.
pub(super) fn emit_camera3d(out: &mut String, cam: &Camera3DDef, duration_ms: u64) -> Result<()> {
    let fov = cam.fov.unwrap_or(50.0);
    let pos = cam.pos.unwrap_or([0.0, 0.0, 0.0]);
    let rot = cam.rot.unwrap_or([0.0, 0.0, 0.0]);
    let dof_strength = cam.dof_strength.unwrap_or(0.0);
    let ir_cam = aiv_ir::Camera3D {
        fov,
        x: pos[0],
        y: pos[1],
        z: pos[2],
        pitch: rot[0],
        yaw: rot[1],
        roll: rot[2],
        dof_focus: cam.dof_focus,
        dof_strength,
        tracks: BTreeMap::new(),
    };
    writeln!(out, "  Camera3D: {}", serde_json::to_string(&ir_cam)?)?;

    let mut cur = [
        pos[0],
        pos[1],
        pos[2],
        rot[0],
        rot[1],
        rot[2],
        fov,
        cam.dof_focus.unwrap_or(772.0),
        dof_strength,
    ];
    let mut times = [0u64; 9];
    let names = [
        "x",
        "y",
        "z",
        "pitch",
        "yaw",
        "roll",
        "fov",
        "dof_focus",
        "dof_strength",
    ];
    let mut prev_t = 0u64;
    for (idx, k) in cam.keys.iter().enumerate() {
        let t = ms(k.at)?;
        ensure!(
            t > prev_t && t <= duration_ms,
            "camera3d.keys[{idx}].at must increase and fit scene duration"
        );
        prev_t = t;
        let ease = k.ease.as_deref().unwrap_or("ease-in-out");
        ensure!(valid_ease(ease), "invalid camera3d key ease '{ease}'");
        let next = [
            k.pos.map(|p| p[0]),
            k.pos.map(|p| p[1]),
            k.pos.map(|p| p[2]),
            k.rot.map(|r| r[0]),
            k.rot.map(|r| r[1]),
            k.rot.map(|r| r[2]),
            k.fov,
            k.dof_focus,
            k.dof_strength,
        ];
        ensure!(
            next.iter().any(Option::is_some),
            "camera3d.keys[{idx}] must animate at least one property"
        );
        for (j, val) in next.into_iter().enumerate() {
            let Some(v) = val else { continue };
            writeln!(
                out,
                "  Cam3D {} from {} to {} from {}ms to {}ms ease {ease}",
                names[j],
                num(cur[j])?,
                num(v)?,
                times[j],
                t
            )?;
            cur[j] = v;
            times[j] = t;
        }
    }
    Ok(())
}

/// Apply automatic anime mouth lip-sync `ScaleY` keyframes to any layer with `"lipSync"`.
pub(super) fn apply_lip_sync(
    story: &mut Story,
    viseme_map: &BTreeMap<String, Vec<VisemeCue>>,
) -> Result<()> {
    for (si, scene) in story.scenes.iter_mut().enumerate() {
        for layer in &mut scene.layers {
            let Some(ls) = layer.lip_sync.take() else {
                continue;
            };
            let cues = viseme_map.get(&ls.tts).with_context(|| {
                format!(
                    "scenes[{si}] lipSync references unknown tts alias '{}'",
                    ls.tts
                )
            })?;
            ensure!(
                layer.keys.iter().all(|k| k.scale_y.is_none()),
                "lipSync cannot be combined with manual scaleY keys on the same layer"
            );
            layer.scale_y = Some(0.18);
            let mut prev_t = 0.0;
            for cue in cues {
                let open = match cue.viseme {
                    "A" => 1.25,
                    "O" => 1.00,
                    "E" => 0.78,
                    "U" => 0.62,
                    "I" => 0.48,
                    _ => 0.18,
                };
                let t = (ls.at + cue.start_sec + 0.015).min(scene.duration);
                if t > prev_t + 0.005 && t <= scene.duration {
                    layer.keys.push(super::Key {
                        at: t,
                        scale_y: Some(open),
                        ease: Some("ease-out".into()),
                        ..Default::default()
                    });
                    prev_t = t;
                }
            }
            layer
                .keys
                .sort_by(|a, b| a.at.partial_cmp(&b.at).unwrap_or(std::cmp::Ordering::Equal));
        }
    }
    Ok(())
}
