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
use base64::Engine;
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
    pub aivmesh: Option<String>,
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
    #[serde(rename = "mouthAlias")]
    pub mouth_alias: Option<String>,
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

fn anime_viseme_svg(viseme: &str) -> &'static [u8] {
    match viseme {
        "A" => br##"<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 96 64'><path d='M12 16 Q48 10 84 16 Q80 54 48 56 Q16 54 12 16 Z' fill='#6D1426' stroke='#1B0D16' stroke-width='4.5' stroke-linejoin='round'/><path d='M18 18 Q48 14 78 18 L74 28 Q48 30 22 28 Z' fill='#FFFFFF'/><path d='M28 45 Q48 35 68 45 Q60 54 48 54 Q36 54 28 45 Z' fill='#E46278'/></svg>"##,
        "E" => br##"<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 96 64'><path d='M10 20 Q48 14 86 20 Q82 44 48 46 Q14 44 10 20 Z' fill='#6D1426' stroke='#1B0D16' stroke-width='4.5' stroke-linejoin='round'/><path d='M16 21 Q48 18 80 21 L77 30 Q48 32 19 30 Z' fill='#FFFFFF'/><path d='M24 39 Q48 34 72 39 Q62 44 48 44 Q34 44 24 39 Z' fill='#E46278'/></svg>"##,
        "I" => br##"<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 96 64'><path d='M14 26 Q48 22 82 26 Q78 40 48 40 Q18 40 14 26 Z' fill='#FFFFFF' stroke='#1B0D16' stroke-width='4.5' stroke-linejoin='round'/><line x1='22' y1='32' x2='74' y2='32' stroke='#C8B8C2' stroke-width='2'/></svg>"##,
        "O" => br##"<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 96 64'><ellipse cx='48' cy='34' rx='22' ry='21' fill='#6D1426' stroke='#1B0D16' stroke-width='4.5'/><path d='M33 22 Q48 18 63 22 L60 28 Q48 29 36 28 Z' fill='#FFFFFF'/><path d='M35 46 Q48 39 61 46 Q55 53 48 53 Q41 53 35 46 Z' fill='#E46278'/></svg>"##,
        "U" => br##"<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 96 64'><ellipse cx='48' cy='34' rx='15' ry='14' fill='#6D1426' stroke='#1B0D16' stroke-width='4.5'/><path d='M39 42 Q48 37 57 42 Q53 46 48 46 Q43 46 39 42 Z' fill='#E46278'/></svg>"##,
        _ => br##"<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 96 64'><path d='M16 32 Q48 38 80 28' fill='none' stroke='#1B0D16' stroke-width='5' stroke-linecap='round'/></svg>"##,
    }
}

fn bake_anime_mouth_cel(visemes: &[VisemeCue], duration_sec: f64) -> Result<Vec<u8>> {
    let fps = 12u32;
    let total = ((duration_sec.max(0.25) * f64::from(fps)).ceil() as usize).clamp(2, 600);
    let mut frames: Vec<&[u8]> = Vec::with_capacity(total);
    for f in 0..total {
        let t = (f as f64 + 0.5) / f64::from(fps);
        let vis = visemes
            .iter()
            .find(|c| t >= c.start_sec && t < c.end_sec)
            .map(|c| c.viseme)
            .unwrap_or("closed");
        frames.push(anime_viseme_svg(vis));
    }
    aiv_assets::cel::encode_frames_mixed(&frames, [96, 64], [fps, 1], false)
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

    // Phase E: Built-in TTS + Automatic Visemes (+ optional Anime Mouth .aivcel)
    ensure!(story.tts.len() <= 64, "maximum 64 TTS lines per story");
    for (i, t) in story.tts.iter().enumerate() {
        let alias = aiv_language::id(&t.id).with_context(|| format!("tts[{i}].id"))?;
        ensure!(
            alias.len() <= 64 && !story.generated.contains_key(&alias),
            "tts[{i}] duplicate or oversized alias '{alias}'"
        );
        let res = aiv_audio::tts::synthesize(&t.text, &t.voice, &t.engine, t.rate)
            .with_context(|| format!("tts[{i}] ({alias})"))?;
        if let Some(mouth_raw) = &t.mouth_alias {
            let mouth_id =
                aiv_language::id(mouth_raw).with_context(|| format!("tts[{i}].mouthAlias"))?;
            ensure!(
                mouth_id.len() <= 64 && !story.generated.contains_key(&mouth_id),
                "tts[{i}] duplicate or oversized mouthAlias '{mouth_id}'"
            );
            let mouth_cel = bake_anime_mouth_cel(&res.visemes, res.duration_sec)
                .with_context(|| format!("tts[{i}] mouthAlias '{mouth_id}'"))?;
            story.generated.insert(mouth_id, mouth_cel);
        }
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
        let encoded = if let Some(b64) = mesh_def.aivmesh.as_deref() {
            ensure!(
                mesh_def.preset.is_none() && mesh_def.obj.is_none(),
                "meshes[{i}] supply exactly one of preset, obj, or aivmesh"
            );
            let raw = base64::engine::general_purpose::STANDARD
                .decode(b64.trim())
                .with_context(|| format!("meshes[{i}] invalid base64 aivmesh"))?;
            aiv_assets::mesh::inspect(&raw)
                .with_context(|| format!("meshes[{i}] invalid aivmesh payload"))?;
            raw
        } else {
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
                _ => bail!("meshes[{i}] supply exactly one of preset, obj, or aivmesh"),
            };
            if let Some(ow) = mesh_def.outline_width {
                ensure!((0.0..=16.0).contains(&ow), "outlineWidth must be 0..=16");
                for m in &mut data.materials {
                    m.outline_width = ow as f32;
                }
            }
            aiv_assets::mesh::encode(&data)?
        };
        story.generated.insert(alias, encoded);
    }

    Ok(viseme_map)
}

/// Emit `Camera3D: {...}` and `Cam3D <prop> from ...` lines for a scene.
pub(super) fn emit_camera3d(
    out: &mut String,
    cam: &Camera3DDef,
    duration_ms: u64,
    canvas_h: u32,
) -> Result<()> {
    let fov = cam.fov.unwrap_or(50.0);
    let pos = cam.pos.unwrap_or([0.0, 0.0, 0.0]);
    let rot = cam.rot.unwrap_or([0.0, 0.0, 0.0]);
    let dof_strength = cam.dof_strength.unwrap_or(0.0);
    let default_focal =
        (f64::from(canvas_h) * 0.5) / (fov.clamp(10.0, 150.0) * 0.5).to_radians().tan();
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
        cam.dof_focus
            .unwrap_or((default_focal * 100.0).round() / 100.0),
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
            let l_start = layer.start.unwrap_or(0.0);
            let l_end = layer.end.unwrap_or(scene.duration).min(scene.duration);
            let l_span = (l_end - l_start).max(0.0);
            if l_span <= 0.01 {
                continue;
            }
            layer.scale_y = Some(0.18);
            let mut prev_t = 0.0;
            let mut push_or_merge = |t_rel: f64, open: f64| {
                if t_rel <= 0.002 || t_rel > l_span {
                    return;
                }
                if let Some(existing) = layer.keys.iter_mut().find(|k| (k.at - t_rel).abs() < 0.004)
                {
                    existing.scale_y = Some(open);
                } else {
                    layer.keys.push(super::Key {
                        at: t_rel,
                        scale_y: Some(open),
                        ease: Some("ease-out".into()),
                        ..Default::default()
                    });
                }
            };
            for cue in cues {
                let open = match cue.viseme {
                    "A" => 1.25,
                    "O" => 1.00,
                    "E" => 0.78,
                    "U" => 0.62,
                    "I" => 0.48,
                    _ => 0.18,
                };
                let t_abs = ls.at + cue.start_sec + 0.015;
                let t_rel = (t_abs - l_start).min(l_span);
                if t_rel > prev_t + 0.005 && t_rel <= l_span {
                    push_or_merge(t_rel, open);
                    prev_t = t_rel;
                }
            }
            // Always close mouth cleanly after the final syllable so it never freezes open.
            if let Some(last) = cues.last() {
                let close_rel = (ls.at + last.end_sec + 0.02 - l_start).min(l_span);
                if close_rel > prev_t + 0.005 {
                    push_or_merge(close_rel, 0.18);
                }
            }
            layer
                .keys
                .sort_by(|a, b| a.at.partial_cmp(&b.at).unwrap_or(std::cmp::Ordering::Equal));
        }
    }
    Ok(())
}
