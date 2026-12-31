//! The model supplies data only. Emit ordinary, editable AIV instructions.
mod acting;
mod anime3d;
mod blocking;
mod choreography;
mod cinema;
mod direction;
mod directions;
pub mod library;
mod performance;
mod puppet;
pub use cinema::{lighting_fx, style_grade};
pub use directions::Plan;
mod effects;
mod illustration;
mod lens;
mod locomotion;
mod media;
mod motion;
mod physics;
mod props;
mod rig;
mod screenplay;
pub mod sim;
mod sound;
mod templates;
mod visual;
mod world;
use aiv_assets::Assets;
use anyhow::{Context, Result, bail, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Artwork {
    id: String,
    svg: Option<String>,
    png: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CelDef {
    id: String,
    fps: Option<u32>,
    size: Option<[u32; 2]>,
    #[serde(default, rename = "loop")]
    looping: bool,
    frames: Vec<String>,
}
use std::{collections::BTreeSet, fmt::Write};

pub const PROMPT: &str = include_str!("../../../docs/model-prompt.txt");
pub const CINEMA_PROMPT: &str = include_str!("../../../docs/cinema-prompt.txt");
pub const DIRECTIONS_PROMPT: &str = include_str!("../../../docs/directions-prompt.txt");
pub const SCHEMA: &str = include_str!("../../../spec/schemas/story.json");
pub const SAMPLE: &str = include_str!("../../../examples/story.json");
pub const CINEMA_SAMPLE: &str = include_str!("../../../examples/cinema_harbor.json");

pub fn prompt_for(mode: &str) -> Result<&'static str> {
    match mode.trim().to_ascii_lowercase().as_str() {
        "full" | "all" | "default" => Ok(PROMPT),
        "cinema" | "2d" | "movie" => Ok(CINEMA_PROMPT),
        "directions" | "cast" | "screenplay" => Ok(DIRECTIONS_PROMPT),
        other => bail!("unknown prompt mode '{other}'. Use full, cinema, or directions"),
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Story {
    #[serde(default)]
    libraries: Vec<String>,
    #[serde(default)]
    profiles: std::collections::BTreeMap<String, rig::human::Style>,
    voices: Option<std::collections::BTreeMap<String, Vec<String>>>,
    #[serde(default, rename = "facePresets")]
    face_presets: Vec<rig::facial::Preset>,
    #[serde(default)]
    wardrobes: Vec<rig::human::Wardrobe>,
    #[serde(default)]
    styles: Vec<props::Style>,
    #[serde(skip)]
    processed: BTreeSet<String>,
    #[serde(skip)]
    suppressed_art: BTreeSet<String>,
    #[serde(default)]
    tweens: Vec<visual::Tween>,
    #[serde(default)]
    motions: Vec<puppet::Clip>,
    #[serde(default)]
    rigs: Vec<puppet::Definition>,
    illustration: Option<illustration::Palette>,
    #[serde(skip)]
    painted: std::collections::BTreeMap<String, String>,
    #[serde(default)]
    media: Vec<media::Clip>,
    #[serde(skip)]
    generated: Assets,
    directions: Option<String>,
    #[serde(default)]
    devices: directions::Devices,
    objects: Option<std::collections::BTreeMap<String, String>>,
    recipes: Option<std::collections::BTreeMap<String, String>>,
    #[serde(default)]
    looks: Vec<visual::Look>,
    title: String,
    #[serde(default)]
    environments: Vec<world::Environment>,
    bpm: Option<f64>,
    #[serde(default, rename = "audioPresets")]
    audio_presets: Vec<sound::Preset>,
    #[serde(default)]
    audio: Vec<sound::Cue>,
    #[serde(skip)]
    movie_tracks: String,
    size: Option<[u32; 2]>,
    fps: Option<u32>,
    #[serde(rename = "scenes")]
    input_scenes: Option<Vec<Scene>>,
    screenplay: Option<screenplay::Script>,
    #[serde(skip)]
    scenes: Vec<Scene>,
    #[serde(default)]
    templates: Vec<templates::Template>,
    #[serde(default)]
    components: Vec<rig::Component>,
    #[serde(default)]
    presets: Vec<effects::Preset>,
    #[serde(default)]
    characters: Vec<motion::Character>,
    #[serde(default)]
    routines: Vec<acting::Routine>,
    #[serde(default)]
    art: Vec<Artwork>,
    #[serde(default)]
    cels: Vec<CelDef>,
    #[serde(default)]
    cloth: Vec<sim::ClothSim>,
    #[serde(default, rename = "fluidFx")]
    fluid_fx: Vec<sim::FluidFxSim>,
    #[serde(default)]
    meshes: Vec<anime3d::MeshDef>,
    #[serde(default)]
    sfx: Vec<anime3d::SfxDef>,
    #[serde(default)]
    music: Vec<anime3d::MusicDef>,
    #[serde(default)]
    tts: Vec<anime3d::TtsDef>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Reaction {
    actor: String,
    at: f64,
    name: String,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Scene {
    #[serde(default)]
    reactions: Vec<Reaction>,
    #[serde(rename = "lightsAt")]
    lights_at: Option<f64>,
    #[serde(rename = "weatherAt")]
    weather_at: Option<f64>,
    #[serde(rename = "weatherFrom")]
    weather_from: Option<world::Weather>,
    sequence: Option<locomotion::ensemble::sequence::Plan>,
    ensemble: Option<locomotion::ensemble::Plan>,
    lens: Option<lens::Lens>,
    choreography: Option<choreography::Plan>,
    look: Option<String>,
    atmosphere: Option<visual::Air>,
    gravity: Option<f64>,
    #[serde(default, rename = "customFurniture")]
    custom_furniture: bool,
    #[serde(default, rename = "lightsOff")]
    lights_off: bool,
    floor: Option<f64>,
    water: Option<physics::Water>,
    #[serde(default)]
    constraints: Vec<physics::Link>,
    environment: Option<String>,
    weather: Option<world::Weather>,
    wind: Option<f64>,
    crowd: Option<u32>,
    layout: Option<world::Layout>,
    #[serde(default)]
    carry: Vec<String>,
    id: Option<String>,
    duration: f64,
    background: Option<String>,
    transition: Option<String>,
    #[serde(rename = "transitionDuration")]
    transition_duration: Option<f64>,
    camera: Option<rig::Camera>,
    #[serde(rename = "camera3d")]
    camera3d: Option<anime3d::Camera3DDef>,
    #[serde(skip)]
    cuts: Vec<(u64, rig::coverage::Shot)>,
    #[serde(default)]
    dialogue: Vec<direction::Line>,
    #[serde(default)]
    performances: Vec<performance::Cue>,
    #[serde(rename = "actingGroup")]
    acting_group: Option<Vec<String>>,
    #[serde(default)]
    blocking: Vec<blocking::Move>,
    #[serde(default, rename = "fitDialogue")]
    fit_dialogue: bool,
    captions: Option<bool>,
    #[serde(default)]
    audio: Vec<sound::Cue>,
    #[serde(skip)]
    tracks: String,
    #[serde(default)]
    interactions: Vec<direction::Interaction>,
    #[serde(skip)]
    clips: Vec<(String, u64, u64)>,
    grade: Option<aiv_ir::Grade>,
    #[serde(rename = "cinemaStyle")]
    cinema_style: Option<String>,
    #[serde(rename = "rackFocus")]
    rack_focus: Option<cinema::RackFocus>,
    template: Option<String>,
    #[serde(default)]
    values: std::collections::BTreeMap<String, String>,
    #[serde(rename = "layers")]
    input_layers: Option<Vec<Layer>>,
    #[serde(skip)]
    layers: Vec<Layer>,
}
#[derive(Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Layer {
    #[serde(rename = "goTo")]
    go_to: Option<String>,
    #[serde(rename = "resumeFrom")]
    resume_from: Option<String>,
    #[serde(default, rename = "exitDoor")]
    exit_door: bool,
    #[serde(default, rename = "openDoor")]
    open_door: bool,
    #[serde(rename = "changeFrom")]
    change_from: Option<props::Kind>,
    #[serde(skip)]
    previous_art: Option<String>,
    #[serde(rename = "crossfadeFrom")]
    crossfade_from: Option<String>,
    #[serde(rename = "crossfadeAt")]
    crossfade_at: Option<f64>,
    #[serde(rename = "heldBy")]
    held_by: Option<String>,
    #[serde(rename = "passTo")]
    pass_to: Option<String>,
    exchange: Option<locomotion::inventory::Exchange>,
    #[serde(skip)]
    initial_seat: Option<(f64, f64)>,
    surface: Option<locomotion::navigation::Surface>,
    #[serde(skip)]
    door_phase: u8,
    #[serde(skip)]
    seat_drop: Option<f64>,
    moves: Option<Vec<locomotion::Move>>,
    #[serde(skip)]
    stride_frames: Vec<locomotion::Frame>,
    facing: Option<rig::human::views::Facing>,
    #[serde(default)]
    turns: Vec<rig::human::views::Turn>,
    #[serde(skip)]
    profile: i8,
    facial: Option<rig::facial::Controls>,
    #[serde(skip)]
    features: Option<rig::facial::Features>,
    wardrobe: Option<String>,
    prop: Option<props::Kind>,
    style: Option<String>,
    floors: Option<u8>,
    lit: Option<bool>,
    z: Option<f64>,
    #[serde(default)]
    cast: bool,
    mirror: Option<f64>,
    #[serde(skip)]
    shade: Option<Box<Layer>>,
    rig: Option<String>,
    cycles: Option<u32>,
    placement: Option<media::Placement>,
    #[serde(skip)]
    sequence: Vec<Layer>,
    d: Option<String>,
    morph: Option<String>,
    tween: Option<String>,
    draw: Option<f64>,
    stroke: Option<f64>,
    reflection: Option<f64>,
    material: Option<visual::Material>,
    body: Option<physics::Body>,
    #[serde(default)]
    cloth: bool,
    #[serde(default)]
    natural: bool,
    routine: Option<String>,
    gesture: Option<acting::Gesture>,
    #[serde(rename = "leftGesture")]
    left_gesture: Option<acting::Gesture>,
    #[serde(skip)]
    hand_cues: Vec<(u64, acting::Gesture)>,
    #[serde(skip)]
    human_face: bool,
    #[serde(skip)]
    breeze: f64,
    id: Option<String>,
    kind: String,
    #[serde(default)]
    depth: i32,
    parallax: Option<f64>,
    shadow: Option<effects::Shadow>,
    path: Option<Vec<[f64; 2]>>,
    preset: Option<String>,
    effect: Option<effects::Particle>,
    seed: Option<u32>,
    amount: Option<u32>,
    parent: Option<String>,
    pivot: Option<[f64; 2]>,
    #[serde(default)]
    fixed: bool,
    component: Option<String>,
    #[serde(default)]
    overrides: std::collections::BTreeMap<String, rig::PartOverride>,
    expression: Option<String>,
    action: Option<String>,
    pose: Option<direction::Pose>,
    head: Option<direction::Head>,
    #[serde(default)]
    beats: Vec<direction::Beat>,
    character: Option<String>,
    voice: Option<String>,
    #[serde(rename = "walkPath")]
    walk_path: Option<Vec<[f64; 2]>>,
    #[serde(rename = "lookAt")]
    look_at: Option<motion::Target>,
    reach: Option<motion::Reach>,
    #[serde(skip)]
    drive: motion::Drive,
    #[serde(default)]
    expressions: Vec<rig::Expression>,
    asset: Option<String>,
    center: Option<[f64; 2]>,
    size: Option<[f64; 2]>,
    radius: Option<f64>,
    text: Option<String>,
    font: Option<f64>,
    #[serde(rename = "fontFamily")]
    font_family: Option<String>,
    typography: Option<aiv_ir::Typography>,
    mask: Option<String>,
    clip: Option<[f64; 4]>,
    blend: Option<String>,
    #[serde(default)]
    composite: bool,
    fx: Option<aiv_ir::Fx>,
    lighting: Option<String>,
    #[serde(rename = "stepFrames")]
    step_frames: Option<u32>,
    color: Option<String>,
    gradient: Option<String>,
    beat: Option<f64>,
    start: Option<f64>,
    end: Option<f64>,
    rotation: Option<f64>,
    scale: Option<f64>,
    #[serde(rename = "scaleX")]
    scale_x: Option<f64>,
    #[serde(rename = "scaleY")]
    scale_y: Option<f64>,
    #[serde(rename = "shearX")]
    shear_x: Option<f64>,
    #[serde(rename = "shearY")]
    shear_y: Option<f64>,
    blur: Option<f64>,
    #[serde(rename = "z3d")]
    z3d: Option<f64>,
    #[serde(rename = "rotX")]
    rot_x: Option<f64>,
    #[serde(rename = "rotY")]
    rot_y: Option<f64>,
    #[serde(rename = "lipSync")]
    lip_sync: Option<anime3d::LipSyncDef>,
    opacity: Option<f64>,
    fade: Option<[f64; 2]>,
    #[serde(default)]
    keys: Vec<Key>,
    count: Option<u32>,
    step: Option<[f64; 2]>,
    delay: Option<f64>,
}
#[derive(Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Key {
    #[serde(skip)]
    path_linear: bool,
    at: f64,
    center: Option<[f64; 2]>,
    rotation: Option<f64>,
    scale: Option<f64>,
    #[serde(rename = "scaleX")]
    scale_x: Option<f64>,
    #[serde(rename = "scaleY")]
    scale_y: Option<f64>,
    #[serde(rename = "shearX")]
    shear_x: Option<f64>,
    #[serde(rename = "shearY")]
    shear_y: Option<f64>,
    blur: Option<f64>,
    #[serde(rename = "z3d")]
    z3d: Option<f64>,
    #[serde(rename = "rotX")]
    rot_x: Option<f64>,
    #[serde(rename = "rotY")]
    rot_y: Option<f64>,
    opacity: Option<f64>,
    ease: Option<String>,
}

fn ms(v: f64) -> Result<u64> {
    ensure!(
        (0.0..=86400.).contains(&v),
        "seconds must be between 0 and 86400"
    );
    Ok((v * 1000.).round() as u64)
}
fn color(s: &str) -> Result<&str> {
    ensure!(
        s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|c| c.is_ascii_hexdigit()),
        "expected #RRGGBB"
    );
    Ok(s)
}
fn num(v: f64) -> Result<String> {
    ensure!(v.abs() <= 100000., "value out of range");
    Ok(v.to_string())
}
fn pair([x, y]: [f64; 2]) -> Result<String> {
    Ok(format!("{},{}", num(x)?, num(y)?))
}
fn scalar(index: usize, v: f64) -> Result<String> {
    match index {
        2 => ensure!((0.001..=100.).contains(&v), "scale must be 0.001 to 100"),
        4 | 5 => ensure!(
            (-100.0..=100.).contains(&v),
            "scaleX/scaleY must be -100 to 100"
        ),
        3 => ensure!((0.0..=1.).contains(&v), "opacity must be 0 to 1"),
        6 | 7 => ensure!((-10.0..=10.).contains(&v), "shear must be -10 to 10"),
        8 => ensure!((0.0..=64.).contains(&v), "blur must be 0 to 64"),
        9 => ensure!(
            (-50000.0..=50000.0).contains(&v),
            "z3d must be -50000 to 50000"
        ),
        _ => (),
    }
    num(v)
}
fn valid_ease(ease: &str) -> bool {
    let low = ease.trim().to_ascii_lowercase();
    matches!(
        low.as_str(),
        "smooth"
            | "linear"
            | "hold"
            | "step"
            | "ease-in"
            | "ease-out"
            | "ease-in-out"
            | "overshoot"
            | "bounce"
    ) || low
        .strip_prefix("bezier(")
        .and_then(|s| s.strip_suffix(')'))
        .is_some_and(|inner| inner.split(',').count() == 4)
}
fn positive(v: f64) -> Result<String> {
    ensure!(v > 0., "expected a positive dimension");
    num(v)
}
fn quoted(v: &str) -> Result<String> {
    ensure!(
        v.len() <= 4096 && !v.contains(['\r', '\n']),
        "use single-line text up to 4096 bytes"
    );
    Ok(serde_json::to_string(v)?)
}
impl Layer {
    fn emit(
        &self,
        out: &mut String,
        id: &str,
        i: u32,
        canvas: [u32; 2],
        duration: u64,
        painted: &std::collections::BTreeMap<String, String>,
    ) -> Result<()> {
        let start = ms(self.start.unwrap_or(0.))? + ms(self.delay.unwrap_or(0.))? * u64::from(i);
        let end = self.end.map(ms).transpose()?.unwrap_or(duration);
        ensure!(
            start < end && end <= duration,
            "expected 0 <= start + delay < end <= scene duration"
        );
        let center = |[x, y]: [f64; 2]| {
            let [dx, dy] = self.step.unwrap_or_default();
            pair([x + dx * f64::from(i), y + dy * f64::from(i)])
        };
        let pos = center(self.center.unwrap_or(canvas.map(|v| f64::from(v) / 2.)))?;
        let kind = match self.kind.as_str() {
            "group" => "group",
            "text" => "text",
            "image" => "image",
            "mesh" => "mesh",
            "circle" => "circle",
            "rect" | "ellipse" | "triangle" | "pill" | "hexagon" | "diamond" | "star" | "light" => {
                "rect"
            }
            _ => bail!(
                "unknown kind '{}'. Use a supported shape, mesh, image, group or text",
                self.kind
            ),
        };
        writeln!(out, "  Object {id} {kind}\n    Center: {pos}")?;
        if self.composite {
            ensure!(kind == "group", "composite requires kind group");
            writeln!(out, "    Composite: true")?;
        }
        if let Some(v) = &self.typography {
            writeln!(out, "    Typography: {}", serde_json::to_string(v)?)?;
        }
        if let Some(v) = &self.mask {
            writeln!(out, "    Mask: {}", aiv_language::id(v)?)?;
        }
        if let Some(v) = &self.clip {
            writeln!(out, "    Clip: {}", serde_json::to_string(v)?)?;
        }
        if let Some(v) = &self.blend {
            writeln!(out, "    Blend: {}", aiv_language::id(v)?)?;
        }
        if let Some(fx) = &self.fx {
            writeln!(out, "    Fx: {}", serde_json::to_string(fx)?)?;
        }
        if let Some(step) = self.step_frames {
            writeln!(out, "    Step: {step}")?;
        }
        if let Some(shadow) = &self.shadow {
            shadow.emit(out)?;
        }
        if let Some(parent) = &self.parent {
            writeln!(out, "    Parent: {}", aiv_language::id(parent)?)?;
        }
        if let Some(pivot) = self.pivot {
            ensure!(kind != "group", "a group has no geometry to offset");
            writeln!(out, "    Pivot: {}", pair(pivot)?)?;
        }
        ensure!(
            kind == "text"
                || (self.text.is_none() && self.font.is_none() && self.font_family.is_none()),
            "text, font, and fontFamily require kind text"
        );
        ensure!(
            kind == "circle" || self.radius.is_none(),
            "radius requires kind circle"
        );
        ensure!(
            matches!(kind, "rect" | "image" | "mesh") || self.size.is_none(),
            "use radius for circles and font for text"
        );
        ensure!(
            matches!(kind, "image" | "mesh") || self.asset.is_none(),
            "asset requires kind image or mesh"
        );
        match kind {
            "group" => ensure!(
                self.color.is_none() && self.gradient.is_none(),
                "groups have no fill"
            ),
            "text" => {
                writeln!(
                    out,
                    "    Text: {}\n    FontSize: {}px",
                    templates::text(
                        self.text.as_deref().context("missing text")?,
                        self.typography.is_some()
                    )?,
                    positive(self.font.unwrap_or(48.))?
                )?;
                if let Some(fam) = &self.font_family {
                    let trimmed = fam.trim();
                    if let Some(tail) = trimmed.strip_prefix('@') {
                        ensure!(
                            matches!(tail, "Latin" | "Bengali" | "Devanagari" | "MeeteiMayek"),
                            "unsupported built-in font @{tail}"
                        );
                        writeln!(out, "    Font: @{tail}")?;
                    } else {
                        writeln!(out, "    Font: {}", aiv_language::id(trimmed)?)?;
                    }
                }
            }
            "circle" => writeln!(
                out,
                "    Radius: {}px",
                positive(self.radius.context("missing radius")?)?
            )?,
            _ => {
                let [w, h] = self.size.context("missing size [width,height]")?;
                writeln!(out, "    Size: {},{}", positive(w)?, positive(h)?)?;
                if matches!(kind, "image" | "mesh") {
                    let alias = self.asset.as_deref().context("missing asset alias")?;
                    ensure!(alias.len() <= 64, "asset alias exceeds 64 bytes");
                    ensure!(
                        self.color.is_none() && self.gradient.is_none(),
                        "image and mesh layers take their colors from the asset"
                    );
                    let alias = painted.get(alias).map_or(alias, String::as_str);
                    writeln!(out, "    Asset: {}", aiv_language::id(alias)?)?;
                } else if self.kind != "rect" {
                    writeln!(out, "    Form: {}", self.kind)?;
                }
            }
        }
        if !matches!(kind, "image" | "mesh" | "group") {
            writeln!(
                out,
                "    Color: {}",
                color(self.color.as_deref().unwrap_or("#FFFFFF"))?
            )?;
        }
        if let Some(c) = &self.gradient {
            writeln!(out, "    Gradient: {}", color(c)?)?;
        }
        if start != 0 || end != duration {
            writeln!(out, "    Span: {start}ms {end}ms")?;
        }
        let alpha = self.opacity.unwrap_or(1.);
        let [fade_in, fade_out] = self.fade.unwrap_or_default();
        let (fi, fo) = (ms(fade_in)?, ms(fade_out)?);
        ensure!(fi + fo <= end - start, "fades exceed layer duration");
        let mut values = [
            pos,
            scalar(1, self.rotation.unwrap_or(0.))?,
            scalar(2, self.scale.unwrap_or(1.))?,
            scalar(3, alpha)?,
            scalar(4, self.scale_x.unwrap_or(1.))?,
            scalar(5, self.scale_y.unwrap_or(1.))?,
            scalar(6, self.shear_x.unwrap_or(0.))?,
            scalar(7, self.shear_y.unwrap_or(0.))?,
            scalar(8, self.blur.unwrap_or(0.))?,
            scalar(9, self.z3d.unwrap_or(0.))?,
            scalar(10, self.rot_x.unwrap_or(0.))?,
            scalar(11, self.rot_y.unwrap_or(0.))?,
        ];
        let prop_names = [
            "Rotation", "Scale", "Opacity", "ScaleX", "ScaleY", "ShearX", "ShearY", "Blur", "Z",
            "RotX", "RotY",
        ];
        let prop_defaults = ["0", "1", "1", "1", "1", "0", "0", "0", "0", "0", "0"];
        for (j, key) in prop_names.iter().enumerate() {
            let value = if j == 2 && fi > 0 {
                "0"
            } else {
                &values[j + 1]
            };
            if value != prop_defaults[j] {
                writeln!(out, "    {key}: {value}")?;
            }
        }
        writeln!(out, "  End")?;
        if fi > 0 {
            writeln!(
                out,
                "  Opacity {id} from 0 to {alpha} from {start}ms to {}ms ease smooth",
                start + fi
            )?;
        }
        if fo > 0 {
            writeln!(
                out,
                "  Opacity {id} from {alpha} to 0 from {}ms to {end}ms ease smooth",
                end - fo
            )?;
        }
        let mut times = [start; 12];
        let mut previous = start;
        let cmd_names = [
            "Move", "Rotate", "Scale", "Opacity", "ScaleX", "ScaleY", "ShearX", "ShearY", "Blur",
            "Z", "RotX", "RotY",
        ];
        for (index, k) in self.keys.iter().enumerate() {
            let time = start + ms(k.at)?;
            ensure!(
                time > previous && time <= end,
                "keys[{index}].at must increase from 0 and fit the visible duration"
            );
            previous = time;
            let ease = k.ease.as_deref().unwrap_or("smooth");
            ensure!(
                valid_ease(ease),
                "keys[{index}].ease must be a supported curve"
            );
            ensure!(
                self.fade.is_none() || k.opacity.is_none(),
                "use fade or opacity keys, not both"
            );
            let next = [
                k.center.map(center).transpose()?,
                k.rotation.map(|v| scalar(1, v)).transpose()?,
                k.scale.map(|v| scalar(2, v)).transpose()?,
                k.opacity.map(|v| scalar(3, v)).transpose()?,
                k.scale_x.map(|v| scalar(4, v)).transpose()?,
                k.scale_y.map(|v| scalar(5, v)).transpose()?,
                k.shear_x.map(|v| scalar(6, v)).transpose()?,
                k.shear_y.map(|v| scalar(7, v)).transpose()?,
                k.blur.map(|v| scalar(8, v)).transpose()?,
                k.z3d.map(|v| scalar(9, v)).transpose()?,
                k.rot_x.map(|v| scalar(10, v)).transpose()?,
                k.rot_y.map(|v| scalar(11, v)).transpose()?,
            ];
            ensure!(
                next.iter().any(Option::is_some),
                "keys[{index}] needs an animated property"
            );
            for (j, value) in next.into_iter().enumerate() {
                let Some(value) = value else { continue };
                let ease = if j == 0 && k.path_linear {
                    "linear"
                } else {
                    ease
                };
                writeln!(
                    out,
                    "  {} {id} from {} to {value} from {}ms to {time}ms ease {ease}",
                    cmd_names[j], values[j], times[j]
                )?;
                values[j] = value;
                times[j] = time;
            }
        }
        Ok(())
    }
}
fn name(id: Option<&str>, prefix: &str, index: usize) -> Result<String> {
    match id {
        Some(s) => {
            ensure!(s.len() <= 64, "id exceeds 64 bytes");
            aiv_language::id(s)
        }
        None => Ok(format!("{prefix}{}", index + 1)),
    }
}

fn parse_with_limit(input: &str, max_bytes: usize) -> Result<(Story, Option<Plan>)> {
    ensure!(
        input.len() <= max_bytes,
        "storyboard exceeds {} MiB",
        max_bytes / (1024 * 1024)
    );
    let extracted = cinema::extract_input(input)?;
    let text = extracted.as_str();
    // Plain Cast scripts and JSON directions share the same parser and plan.
    let wrapped;
    let text = if directions::is_cast(text) {
        wrapped = serde_json::json!({"title":"Screenplay","directions":text}).to_string();
        &wrapped
    } else {
        text
    };
    let mut story: Story = serde_json::from_str(text).context("storyboard JSON")?;
    directions::validate_devices(&story)?;
    if let Some(lines) = story.directions.take() {
        ensure!(
            story.screenplay.is_none() && story.input_scenes.is_none(),
            "directions replace screenplay and scenes"
        );
        let plan = directions::plan(
            text,
            &lines,
            story.recipes.take().unwrap_or_default(),
            &story.devices,
            story.size.unwrap_or([1280, 720]),
        )?;
        let expanded = serde_json::from_str(&plan.storyboard)?;
        Ok((expanded, Some(plan)))
    } else {
        ensure!(
            story.voices.is_none(),
            "voices requires Cast or paired dialogue directions"
        );
        ensure!(story.objects.is_none(), "objects require Scene directions");
        ensure!(
            story.devices.is_empty() || story.screenplay.is_none(),
            "devices require Scene directions"
        );
        ensure!(story.recipes.is_none(), "recipes require directions");
        Ok((story, None))
    }
}

fn parse(input: &str) -> Result<(Story, Option<Plan>)> {
    parse_with_limit(input, 1024 * 1024)
}

pub fn expand(input: &str) -> Result<String> {
    let (mut story, _) = parse(input)?;
    ensure!(
        story.libraries.is_empty(),
        "libraries require compile_with_libraries or aiv story --library/--assets"
    );
    source(&mut story, &mut Assets::new(), &mut |_| {
        bail!("voice or video requires compile with local assets")
    })
}

/// Resolve only the images and voice clips explicitly referenced by this storyboard.
pub fn compile(
    input: &str,
    mut load: impl FnMut(&str) -> Result<Vec<u8>>,
) -> Result<super::Project> {
    Ok(compile_with_plan(input, &mut load)?.0)
}

/// Return the reviewed, expanded storyboard alongside its compiled project.
pub fn compile_with_plan(
    input: &str,
    load: impl FnMut(&str) -> Result<Vec<u8>>,
) -> Result<(super::Project, Option<Plan>)> {
    compile_with_libraries(input, &[], load, |name| {
        bail!("library '{name}' requires --library, --assets, or compile_with_libraries")
    })
}

/// Compile a storyboard with optional external Show Bible libraries (`extra_libraries`
/// plus any `"libraries": [...]` declared inside the storyboard JSON).
pub fn compile_with_libraries(
    input: &str,
    extra_libraries: &[(&str, &str)],
    mut load: impl FnMut(&str) -> Result<Vec<u8>>,
    load_library: impl FnMut(&str) -> Result<String>,
) -> Result<(super::Project, Option<Plan>)> {
    let merged = library::resolve_and_merge(input, extra_libraries, load_library)?;
    let max_bytes = if merged.used_libraries {
        library::MAX_MERGED_STORY_BYTES
    } else {
        1024 * 1024
    };
    let (mut story, mut plan) = parse_with_limit(&merged.json, max_bytes)?;
    let mut voices = Assets::new();
    let source = source(&mut story, &mut voices, &mut load)?;
    if let Some(plan) = plan.as_mut() {
        let mut board: serde_json::Value = serde_json::from_str(&plan.storyboard)?;
        for (i, scene) in story.scenes.iter().enumerate() {
            if scene.fit_dialogue {
                board["scenes"][i]["duration"] = scene.duration.into();
            }
            if board["scenes"][i]["sequence"].is_object() {
                board["scenes"][i]["duration"] = scene.duration.into();
                if let Some(note) = plan.shots.get_mut(i)
                    && let Some((prefix, _)) = note.rsplit_once(" · ")
                {
                    *note = format!("{prefix} · {:.2}s", scene.duration);
                }
            }
        }
        plan.storyboard = serde_json::to_string_pretty(&board)?;
        ensure!(
            plan.storyboard.len() <= max_bytes,
            "expanded storyboard exceeds {} MiB",
            max_bytes / (1024 * 1024)
        );
    }
    let movie = aiv_language::parse(&source)?;
    let referenced_images: BTreeSet<String> = movie
        .scenes
        .iter()
        .flat_map(|s| &s.nodes)
        .filter_map(|n| match &n.shape {
            aiv_ir::Shape::Image { asset, .. } => Some(asset.clone()),
            _ => None,
        })
        .collect();
    let mut inline = Assets::new();
    for (i, art) in story.art.into_iter().enumerate() {
        let alias = aiv_language::id(&art.id).with_context(|| format!("art[{i}].id"))?;
        ensure!(
            alias.len() <= 64 && !inline.contains_key(&alias),
            "art[{i}] duplicate or oversized alias {alias}"
        );
        ensure!(
            rig::asset(&alias).is_none(),
            "reserved built-in artwork name {alias}"
        );
        let bytes = match (art.svg, art.png) {
            (Some(svg), None) => {
                aiv_assets::svg(svg.as_bytes())
                    .with_context(|| format!("art[{i}] invalid SVG {alias}"))?;
                svg.into_bytes()
            }
            (None, Some(png)) => {
                let bytes = STANDARD
                    .decode(png)
                    .with_context(|| format!("art[{i}] invalid base64 PNG"))?;
                ensure!(aiv_assets::is_png(&bytes), "art[{i}] expected PNG bytes");
                bytes
            }
            _ => bail!("art[{i}] supply exactly one of svg or png"),
        };
        let key = story.painted.get(&alias).unwrap_or(&alias);
        ensure!(
            inline.insert(key.clone(), bytes).is_none(),
            "duplicate artwork {alias}"
        );
    }
    ensure!(story.cels.len() <= 32, "maximum 32 cel sequences");
    let mut cel_used = BTreeSet::new();
    for (i, cel) in story.cels.into_iter().enumerate() {
        let alias = aiv_language::id(&cel.id).with_context(|| format!("cels[{i}].id"))?;
        ensure!(
            alias.len() <= 64
                && !story.generated.contains_key(&alias)
                && !inline.contains_key(&alias),
            "cels[{i}] duplicate or oversized alias {alias}"
        );
        ensure!(
            !cel.frames.is_empty() && cel.frames.len() <= aiv_assets::cel::MAX_FRAMES,
            "cels[{i}] needs 1..=3600 frames"
        );
        // Skip expensive rasterization/encoding for unused Show Bible cel sequences.
        if merged.library_cels.contains(&alias) && !referenced_images.contains(&alias) {
            continue;
        }
        let mut raw_frames = Vec::with_capacity(cel.frames.len());
        for (fi, entry) in cel.frames.iter().enumerate() {
            let trimmed = entry.trim();
            let bytes = if trimmed.starts_with('<') {
                aiv_assets::svg(trimmed.as_bytes())
                    .with_context(|| format!("cels[{i}].frames[{fi}] invalid SVG"))?;
                trimmed.as_bytes().to_vec()
            } else if let Some(found) =
                inline.get(story.painted.get(trimmed).map_or(trimmed, String::as_str))
            {
                cel_used.insert(
                    story
                        .painted
                        .get(trimmed)
                        .map_or(trimmed, String::as_str)
                        .to_owned(),
                );
                found.clone()
            } else {
                let decoded = STANDARD.decode(trimmed).with_context(|| {
                    format!("cels[{i}].frames[{fi}] invalid art alias or base64 PNG")
                })?;
                ensure!(
                    aiv_assets::is_png(&decoded),
                    "cels[{i}].frames[{fi}] expected PNG bytes"
                );
                decoded
            };
            raw_frames.push(bytes);
        }
        let cel_size = match cel.size {
            Some(sz) => sz,
            None => aiv_assets::image_size(&raw_frames[0])?,
        };
        let cel_fps = cel.fps.unwrap_or(12);
        let refs: Vec<&[u8]> = raw_frames.iter().map(Vec::as_slice).collect();
        let encoded =
            aiv_assets::cel::encode_frames_mixed(&refs, cel_size, [cel_fps, 1], cel.looping)
                .with_context(|| format!("cels[{i}] encode"))?;
        story.generated.insert(alias, encoded);
    }
    let assets = super::load_assets(&movie, |alias, ext| {
        if ext == "wav" {
            return voices.remove(alias).context("missing voice");
        }
        if let Some(video) = story.generated.remove(alias) {
            return Ok(video);
        }
        if let Some(svg) = rig::asset(alias) {
            return Ok(svg.into_bytes());
        }
        let bytes = match inline.remove(alias) {
            Some(b) => b,
            None => load(alias)?,
        };
        if aiv_assets::cel::is_cel(&bytes)
            || aiv_assets::mesh::is_mesh(&bytes)
            || aiv_assets::is_font(&bytes)
        {
            return Ok(bytes);
        }
        let still = aiv_assets::still_image(bytes)?;
        ensure!(still.len() <= 64 * 1024 * 1024, "image exceeds 64 MiB");
        Ok(still)
    })?;
    // Trimming and short spans can legitimately omit some sequence frames.
    for frame in story.media.iter().flat_map(media::Clip::frames) {
        inline.remove(story.painted.get(frame).unwrap_or(frame));
    }
    for alias in &cel_used {
        inline.remove(alias);
    }
    for alias in story.rigs.iter().filter_map(|r| r.image.as_ref()) {
        inline.remove(story.painted.get(alias).unwrap_or(alias));
    }
    for alias in directions::device_art(&story.devices) {
        inline.remove(story.painted.get(alias).unwrap_or(alias));
    }
    for alias in &story.processed {
        inline.remove(story.painted.get(alias).unwrap_or(alias));
    }
    for alias in &merged.library_art {
        inline.remove(story.painted.get(alias).unwrap_or(alias));
    }
    for alias in &story.suppressed_art {
        inline.remove(story.painted.get(alias).unwrap_or(alias));
    }
    ensure!(inline.is_empty(), "unused artwork {:?}", inline.keys());
    Ok((
        super::Project {
            source,
            movie,
            assets,
        },
        plan,
    ))
}

fn source(
    story: &mut Story,
    voices: &mut Assets,
    load: &mut impl FnMut(&str) -> Result<Vec<u8>>,
) -> Result<String> {
    let size = story.size.unwrap_or([1280, 720]);
    let fps = story.fps.unwrap_or(30);
    ensure!(
        size.iter().all(|v| (1..=8192).contains(v)) && size[0] * size[1] <= 16777216,
        "invalid canvas size"
    );
    ensure!((1..=240).contains(&fps), "fps must be 1 to 240");
    // Limit the number of copies before expanding shared profiles.
    ensure!(
        story.characters.len() <= 128,
        "maximum 128 character definitions"
    );
    ensure!(story.profiles.len() <= 128, "maximum 128 profiles");
    for id in story.profiles.keys() {
        name(Some(id), "", 0)?;
    }
    for c in &mut story.characters {
        if let Some(key) = c.profile.take() {
            ensure!(c.human.is_none(), "profile replaces human");
            c.human = Some(
                story
                    .profiles
                    .get(&key)
                    .with_context(|| format!("unknown profile {key}"))?
                    .clone(),
            );
        }
    }
    rig::human::prepare(story)?;
    rig::facial::validate(&story.face_presets)?;
    match (story.input_scenes.take(), story.screenplay.take()) {
        (Some(scenes), None) => story.scenes = scenes,
        (None, Some(script)) => screenplay::plan(story, script, size, voices, load)?,
        _ => bail!("supply either scenes or screenplay"),
    }
    ensure!(
        (1..=1000).contains(&story.scenes.len()),
        "use 1 to 1000 scenes"
    );
    let mut body = String::new();
    let mut clock = 0;
    let viseme_map = anime3d::prepare_generated_assets(story, voices)?;
    locomotion::ensemble::sequence::time_voices(story, voices, load)?;
    for (index, s) in story.scenes.iter().enumerate() {
        ensure!(
            ms(s.duration).with_context(|| format!("scenes[{index}].duration"))? > 0,
            "scenes[{index}] duration must be positive"
        );
    }
    templates::expand(story)?;
    cinema::prepare(story)?;
    anime3d::apply_lip_sync(story, &viseme_map)?;
    locomotion::ensemble::prepare(story, size)?;
    choreography::prepare(story, size)?;
    sound::timing(story)?;
    illustration::prepare(story)?;
    world::prepare(story, size)?;
    locomotion::navigation::prepare(story)?;
    props::prepare(story)?;
    visual::prepare(story, size)?;
    effects::prepare(story, size)?;
    acting::prepare(story)?;
    motion::prepare(story, size, voices, load)?;
    locomotion::inventory::prepare(story)?;
    for scene in &mut story.scenes {
        rig::coverage::direct(scene, size)?;
    }
    props::apply_changes(story)?;
    media::prepare(story, size, load)?;
    let mut artwork = std::collections::BTreeMap::new();
    let mut suppressed = BTreeSet::new();
    rig::validate_components(&story.components)?;
    puppet::prepare(story, load)?;
    lens::prepare(story, size)?;
    let mut scenes = BTreeSet::new();
    let mut count = 0;
    for (index, s) in story.scenes.iter().enumerate() {
        let id =
            name(s.id.as_deref(), "scene", index).with_context(|| format!("scenes[{index}].id"))?;
        ensure!(
            scenes.insert(id.clone()),
            "scenes[{index}] duplicate id {id}"
        );
        let duration = ms(s.duration).with_context(|| format!("scenes[{index}].duration"))?;
        ensure!(
            duration > 0 && clock + duration <= 86400000,
            "scenes[{index}] duration must be positive and total at most 24h"
        );
        let bg = color(s.background.as_deref().unwrap_or("#101B30"))
            .with_context(|| format!("scenes[{index}].background"))?;
        writeln!(
            body,
            "Scene {id} from {clock}ms to {}ms\n  Background: {bg}",
            clock + duration
        )?;
        if let Some(g) = &s.grade {
            writeln!(body, "  Grade: {}", serde_json::to_string(g)?)?;
        }
        if let Some(cam) = &s.camera3d {
            anime3d::emit_camera3d(&mut body, cam, duration, size[1])
                .with_context(|| format!("scenes[{index}].camera3d"))?;
        }
        if let Some(tr) = &s.transition {
            ensure!(
                index > 0
                    && matches!(
                        tr.as_str(),
                        "dissolve" | "wipe" | "slide" | "iris" | "blinds" | "fade"
                    ),
                "scenes[{index}] use dissolve, wipe, slide, iris, blinds or fade after the first scene"
            );
            let length = s
                .transition_duration
                .map(ms)
                .transpose()?
                .unwrap_or(duration.min(500));
            ensure!(
                length > 0 && length <= duration,
                "transitionDuration must fit scene {id}"
            );
            writeln!(body, "  Transition: {tr} {length}ms")?;
        } else {
            ensure!(
                s.transition_duration.is_none(),
                "transitionDuration requires transition"
            );
        }
        body.push_str(&s.tracks);
        for (alias, start, end) in &s.clips {
            writeln!(
                body,
                "  Clip {alias} from {start}ms to {end}ms mix {{\"voice\":true}}"
            )?;
        }
        rig::emit(
            story,
            s,
            size,
            duration,
            &mut rig::EmitState {
                count: &mut count,
                body: &mut body,
                artwork: &mut artwork,
                suppressed: &mut suppressed,
            },
        )
        .map_err(|e| anyhow::anyhow!("scenes[{index}].{e:#}"))?;
        writeln!(body, "End")?;
        clock += duration;
    }
    story.suppressed_art.extend(suppressed);
    story
        .art
        .extend(artwork.into_iter().map(|(id, svg)| Artwork {
            id,
            svg: Some(svg),
            png: None,
        }));
    Ok(format!(
        "AIV 1.0\nTitle: {}\nSize: {}x{}\nFPS: {fps}\nDuration: {clock}ms\n{}{body}",
        quoted(&story.title)?,
        size[0],
        size[1],
        story.movie_tracks
    ))
}
