use serde::{Deserialize, Serialize};

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

fn is_false(v: &bool) -> bool {
    !*v
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Typography {
    pub tracking: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub leading: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub align: Option<String>,
    pub bold: bool,
    pub italic: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reveal: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seconds: Option<f64>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Grade {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub filter: Option<String>,
    pub exposure: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub saturation: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contrast: Option<f64>,
    pub vignette: f64,
    pub grain: f64,
    #[serde(skip_serializing_if = "is_zero")]
    pub bloom: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bloom_threshold: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bloom_radius: Option<f64>,
    #[serde(skip_serializing_if = "is_zero")]
    pub temperature: f64,
    #[serde(skip_serializing_if = "is_zero")]
    pub tint: f64,
}

impl Grade {
    pub fn uses_cinema(&self) -> bool {
        self.bloom != 0.0
            || self.bloom_threshold.is_some()
            || self.bloom_radius.is_some()
            || self.temperature != 0.0
            || self.tint != 0.0
            || matches!(
                self.filter.as_deref(),
                Some("ghibli" | "cinema" | "moonlight" | "golden" | "anime")
            )
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Ease {
    Hold,
    EaseIn,
    EaseOut,
    EaseInOut,
    Overshoot,
    Bounce,
    Bezier { x1: f64, y1: f64, x2: f64, y2: f64 },
}

/// Evaluate normalized interpolation parameter `u` in `[0, 1]`.
pub fn eval_ease(u: f64, smooth: bool, ease: Option<&Ease>) -> f64 {
    let u = u.clamp(0.0, 1.0);
    match ease {
        None => {
            if smooth {
                u * u * (3.0 - 2.0 * u)
            } else {
                u
            }
        }
        Some(Ease::Hold) => {
            if u >= 1.0 {
                1.0
            } else {
                0.0
            }
        }
        Some(Ease::EaseIn) => u * u * u,
        Some(Ease::EaseOut) => {
            let v = 1.0 - u;
            1.0 - v * v * v
        }
        Some(Ease::EaseInOut) => {
            if u < 0.5 {
                4.0 * u * u * u
            } else {
                1.0 - (-2.0 * u + 2.0).powi(3) / 2.0
            }
        }
        Some(Ease::Overshoot) => {
            const C1: f64 = 1.70158;
            const C3: f64 = C1 + 1.0;
            1.0 + C3 * (u - 1.0).powi(3) + C1 * (u - 1.0).powi(2)
        }
        Some(Ease::Bounce) => {
            const N1: f64 = 7.5625;
            const D1: f64 = 2.75;
            if u < 1.0 / D1 {
                N1 * u * u
            } else if u < 2.0 / D1 {
                let x = u - 1.5 / D1;
                N1 * x * x + 0.75
            } else if u < 2.5 / D1 {
                let x = u - 2.25 / D1;
                N1 * x * x + 0.9375
            } else {
                let x = u - 2.625 / D1;
                N1 * x * x + 0.984375
            }
        }
        Some(Ease::Bezier { x1, y1, x2, y2 }) => cubic_bezier(u, *x1, *y1, *x2, *y2),
    }
}

fn bezier_sample(t: f64, p1: f64, p2: f64) -> f64 {
    let mt = 1.0 - t;
    3.0 * mt * mt * t * p1 + 3.0 * mt * t * t * p2 + t * t * t
}

fn bezier_deriv(t: f64, p1: f64, p2: f64) -> f64 {
    let mt = 1.0 - t;
    3.0 * mt * mt * p1 + 6.0 * mt * t * (p2 - p1) + 3.0 * t * t * (1.0 - p2)
}

fn cubic_bezier(u: f64, x1: f64, y1: f64, x2: f64, y2: f64) -> f64 {
    if u <= 0.0 {
        return 0.0;
    }
    if u >= 1.0 {
        return 1.0;
    }
    let x1 = x1.clamp(0.0, 1.0);
    let x2 = x2.clamp(0.0, 1.0);
    let mut lo = 0.0;
    let mut hi = 1.0;
    let mut t = u;
    for _ in 0..12 {
        let x = bezier_sample(t, x1, x2) - u;
        if x.abs() < 1e-7 {
            break;
        }
        if x < 0.0 {
            lo = t;
        } else {
            hi = t;
        }
        let d = bezier_deriv(t, x1, x2);
        let next = if d.abs() > 1e-6 {
            t - x / d
        } else {
            0.5 * (lo + hi)
        };
        t = if next > lo && next < hi {
            next
        } else {
            0.5 * (lo + hi)
        };
    }
    bezier_sample(t, y1, y2)
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct RimLight {
    pub angle: f64,
    pub width: f64,
    pub softness: f64,
    pub color: String,
    pub intensity: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct CelShade {
    pub angle: f64,
    pub width: f64,
    pub softness: f64,
    pub color: String,
    pub opacity: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Glow {
    pub radius: f64,
    pub intensity: f64,
    #[serde(skip_serializing_if = "is_zero")]
    pub threshold: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Outline {
    pub width: f64,
    pub color: String,
    pub opacity: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Tint {
    pub color: String,
    pub amount: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Fx {
    #[serde(skip_serializing_if = "is_zero")]
    pub blur: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub glow: Option<Glow>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rim: Option<RimLight>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shade: Option<CelShade>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outline: Option<Outline>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tint: Option<Tint>,
}

impl Fx {
    pub fn is_empty(&self) -> bool {
        self.blur == 0.0
            && self.glow.is_none()
            && self.rim.is_none()
            && self.shade.is_none()
            && self.outline.is_none()
            && self.tint.is_none()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Camera3D {
    pub fov: f64,
    #[serde(skip_serializing_if = "is_zero")]
    pub x: f64,
    #[serde(skip_serializing_if = "is_zero")]
    pub y: f64,
    #[serde(skip_serializing_if = "is_zero")]
    pub z: f64,
    #[serde(skip_serializing_if = "is_zero")]
    pub pitch: f64,
    #[serde(skip_serializing_if = "is_zero")]
    pub yaw: f64,
    #[serde(skip_serializing_if = "is_zero")]
    pub roll: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dof_focus: Option<f64>,
    #[serde(skip_serializing_if = "is_zero")]
    pub dof_strength: f64,
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub tracks: std::collections::BTreeMap<String, Track>,
}

impl Default for Camera3D {
    fn default() -> Self {
        Self {
            fov: 50.0,
            x: 0.0,
            y: 0.0,
            z: 0.0,
            pitch: 0.0,
            yaw: 0.0,
            roll: 0.0,
            dof_focus: None,
            dof_strength: 0.0,
            tracks: std::collections::BTreeMap::new(),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Camera3DState {
    pub fov: f64,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub pitch: f64,
    pub yaw: f64,
    pub roll: f64,
    pub dof_focus: Option<f64>,
    pub dof_strength: f64,
}

impl Camera3D {
    pub fn at(&self, t: f64) -> Camera3DState {
        let eval = |k: &str, d: f64| self.tracks.get(k).map_or(d, |tr| tr.at(t));
        Camera3DState {
            fov: eval("fov", self.fov).clamp(10.0, 150.0),
            x: eval("x", self.x),
            y: eval("y", self.y),
            z: eval("z", self.z),
            pitch: eval("pitch", self.pitch),
            yaw: eval("yaw", self.yaw),
            roll: eval("roll", self.roll),
            dof_focus: self
                .tracks
                .get("dof_focus")
                .map(|tr| tr.at(t))
                .or(self.dof_focus),
            dof_strength: eval("dof_strength", self.dof_strength).clamp(0.0, 4.0),
        }
    }
}

pub type Point = [f64; 2];

#[derive(Serialize, Debug)]
pub struct Movie {
    pub title: String,
    pub size: [u32; 2],
    pub fps: [u32; 2],
    pub duration: u64,
    pub scenes: Vec<Scene>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub audio: Vec<Clip>,
}

#[derive(Serialize, Debug)]
pub struct Scene {
    pub id: String,
    pub start: u64,
    pub end: u64,
    pub background: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub grade: Option<Grade>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub camera3d: Option<Camera3D>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transition: Option<Transition>,
    pub nodes: Vec<Node>,
    pub notes: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub audio: Vec<Clip>,
}

#[derive(Serialize, Debug)]
pub struct Transition {
    pub kind: String,
    pub duration: u64,
}

#[derive(Serialize, Debug)]
pub struct Span {
    pub start: u64,
    pub end: u64,
    pub offset: u64,
}

#[derive(Serialize, Debug)]
pub struct Clip {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub offset: Option<u64>,
    pub asset: String,
    pub start: u64,
    pub end: u64,
    pub gain: f64,
    pub fade_in: u64,
    pub fade_out: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mix: Option<Mix>,
}

#[derive(Default, Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Mix {
    pub pan: f64,
    pub duck: f64,
    pub voice: bool,
    #[serde(rename = "loop")]
    pub looping: bool,
    #[serde(skip_serializing_if = "is_zero")]
    pub reverb: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lowpass: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub highpass: Option<f64>,
    #[serde(skip_serializing_if = "is_zero")]
    pub compress: f64,
}

impl Mix {
    pub fn uses_dsp(&self) -> bool {
        self.reverb != 0.0
            || self.lowpass.is_some()
            || self.highpass.is_some()
            || self.compress != 0.0
    }
}

#[derive(Serialize, Debug)]
pub struct Shadow {
    pub offset: Point,
    pub blur: f64,
    pub color: u32,
    pub opacity: f64,
}

#[derive(Serialize, Debug)]
pub struct Node {
    pub id: String,
    pub line: usize,
    pub center: Point,
    pub color: u32,
    pub layer: u32,
    pub shape: Shape,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub typography: Option<Typography>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mask: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clip: Option<[f64; 4]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blend: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shadow: Option<Shadow>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pivot: Option<Point>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub form: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gradient: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub span: Option<Span>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub step_frames: Option<u32>,
    #[serde(skip_serializing_if = "is_false")]
    pub composite: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fx: Option<Fx>,
    pub moves: Vec<Motion>,
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub tracks: std::collections::BTreeMap<String, Track>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Track {
    pub initial: f64,
    pub keys: Vec<Key>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Key {
    pub start: u64,
    pub end: u64,
    pub from: f64,
    pub to: f64,
    pub smooth: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ease: Option<Ease>,
}

impl Track {
    pub fn at(&self, t: f64) -> f64 {
        let i = self.keys.partition_point(|k| k.start as f64 <= t);
        if i == 0 {
            return self.initial;
        }
        let k = &self.keys[i - 1];
        if t >= k.end as f64 || k.end <= k.start {
            return k.to;
        }
        let u = ((t - k.start as f64) / (k.end - k.start) as f64).clamp(0., 1.);
        k.from + (k.to - k.from) * eval_ease(u, k.smooth, k.ease.as_ref())
    }
}

#[derive(Serialize, Debug)]
pub enum Shape {
    Group {},
    Circle(f64),
    Rect(Point),
    Text {
        value: String,
        size: f64,
        font: String,
    },
    Image {
        asset: String,
        size: Point,
    },
    Mesh {
        asset: String,
        size: Point,
    },
}

#[derive(Serialize, Debug)]
pub struct Motion {
    pub start: u64,
    pub end: u64,
    pub from: Point,
    pub to: Point,
    pub smooth: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ease: Option<Ease>,
}

impl Node {
    pub fn position(&self, t: f64) -> Point {
        let mut p = self.center;
        for m in &self.moves {
            if t < m.start as f64 {
                break;
            }
            if t >= m.end as f64 || m.end <= m.start {
                p = m.to;
                continue;
            }
            let u = ((t - m.start as f64) / (m.end - m.start) as f64).clamp(0., 1.);
            let e = eval_ease(u, m.smooth, m.ease.as_ref());
            return std::array::from_fn(|i| m.from[i] + (m.to[i] - m.from[i]) * e);
        }
        p
    }
}

impl Movie {
    /// Scenes are ordered and disjoint. Gaps have no active scene.
    pub fn scene_at(&self, t: f64) -> Option<&Scene> {
        self.scenes
            .get(self.scenes.partition_point(|s| s.end as f64 <= t))
            .filter(|s| s.start as f64 <= t)
    }
    pub fn frames(&self) -> u64 {
        if self.fps[1] == 0 {
            return 0;
        }
        (u128::from(self.duration) * u128::from(self.fps[0]))
            .div_ceil(48000 * u128::from(self.fps[1])) as u64
    }
    pub fn tick(&self, frame: u64) -> f64 {
        let den = u128::from(self.fps[0]);
        if den == 0 {
            return 0.;
        }
        let num = u128::from(frame) * 48000 * u128::from(self.fps[1]);
        let q = num / den;
        let r = num % den;
        let t = q as f64 + (r as f64 / den as f64);
        if q < u128::from(self.duration) && t >= self.duration as f64 {
            (self.duration as f64).next_down()
        } else {
            t
        }
    }
}

/// Scene-space affine transform of a joint. Descendants live in its local coordinates.
/// `matrix` is `[m00, m01, m10, m11]` mapping local `[x, y]` to:
/// `[joint[0] + m00 * x + m01 * y, joint[1] + m10 * x + m11 * y]`.
#[derive(Clone, Copy, Debug)]
pub struct Pose {
    pub joint: Point,
    pub z: f64,
    pub angle: f64,
    pub rot_x: f64,
    pub rot_y: f64,
    pub scale: f64,
    pub opacity: f64,
    pub local_opacity: f64,
    pub matrix: [f64; 4],
    pub step_frames: u32,
}

impl Pose {
    pub fn map(&self, [x, y]: Point) -> Point {
        [
            self.joint[0] + self.matrix[0] * x + self.matrix[1] * y,
            self.joint[1] + self.matrix[2] * x + self.matrix[3] * y,
        ]
    }

    pub fn effective_scale(&self) -> f64 {
        let col0 = self.matrix[0].hypot(self.matrix[2]);
        let col1 = self.matrix[1].hypot(self.matrix[3]);
        col0.max(col1)
    }

    pub fn is_uniform_rigid(&self) -> bool {
        let (s, c) = self.angle.to_radians().sin_cos();
        let sc = self.scale * c;
        let ss = self.scale * s;
        (self.matrix[0] - sc).abs() < 1e-9
            && (self.matrix[1] + ss).abs() < 1e-9
            && (self.matrix[2] - ss).abs() < 1e-9
            && (self.matrix[3] - sc).abs() < 1e-9
    }

    pub fn has_3d(&self) -> bool {
        self.z.abs() > 1e-6 || self.rot_x.abs() > 1e-6 || self.rot_y.abs() > 1e-6
    }
}

fn mat_mul(a: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    [
        a[0] * b[0] + a[1] * b[2],
        a[0] * b[1] + a[1] * b[3],
        a[2] * b[0] + a[3] * b[2],
        a[2] * b[1] + a[3] * b[3],
    ]
}

fn local_matrix(angle: f64, sx: f64, sy: f64, shx: f64, shy: f64) -> [f64; 4] {
    let (s, c) = angle.to_radians().sin_cos();
    // R(angle) * Shear(shx, shy) * Scale(sx, sy)
    let sh_sc = [sx, shx * sy, shy * sx, sy];
    mat_mul([c, -s, s, c], sh_sc)
}

fn quantize_tick(t: f64, fps: [u32; 2], step: u32) -> f64 {
    if step <= 1 || fps[0] == 0 || fps[1] == 0 {
        return t;
    }
    let step_ticks = 48000.0 * f64::from(fps[1]) * f64::from(step) / f64::from(fps[0]);
    if !step_ticks.is_finite() || step_ticks <= 0.0 {
        return t;
    }
    ((t / step_ticks).floor() * step_ticks).max(0.0)
}

impl Scene {
    /// Resolve parents independently of layer order. Memoize shared ancestors.
    pub fn poses(&self, t: f64) -> anyhow::Result<Vec<Pose>> {
        self.poses_with_fps(t, [30, 1])
    }

    /// Resolve parents with FPS-aware stepped frame quantization ("on 2s", "on 3s").
    pub fn poses_with_fps(&self, t: f64, fps: [u32; 2]) -> anyhow::Result<Vec<Pose>> {
        use std::collections::BTreeMap;
        let names: BTreeMap<_, _> = self
            .nodes
            .iter()
            .enumerate()
            .map(|(i, n)| (n.id.as_str(), i))
            .collect();
        let root = Pose {
            joint: [0., 0.],
            z: 0.,
            scale: 1.,
            angle: 0.,
            rot_x: 0.,
            rot_y: 0.,
            opacity: 1.,
            local_opacity: 1.,
            matrix: [1., 0., 0., 1.],
            step_frames: 1,
        };
        let mut result = vec![root; self.nodes.len()];
        let mut ready = vec![false; self.nodes.len()];
        let mut chain = Vec::new();
        for i in 0..self.nodes.len() {
            let mut at = i;
            let mut base = loop {
                if ready[at] {
                    break result[at];
                }
                anyhow::ensure!(chain.len() < 25, "invalid hierarchy");
                chain.push(at);
                let Some(id) = self.nodes[at].parent.as_deref() else {
                    break root;
                };
                at = *names
                    .get(id)
                    .ok_or_else(|| anyhow::anyhow!("missing parent"))?;
            };
            while let Some(j) = chain.pop() {
                let n = &self.nodes[j];
                let parent_composite = n
                    .parent
                    .as_deref()
                    .and_then(|pid| names.get(pid))
                    .is_some_and(|&pi| self.nodes[pi].composite);
                let step = n.step_frames.unwrap_or(base.step_frames);
                let eval_t = quantize_tick(t, fps, step);
                let value = |k: &str, d: f64| n.tracks.get(k).map_or(d, |track| track.at(eval_t));
                let hidden = n
                    .span
                    .as_ref()
                    .is_some_and(|s| t < s.start as f64 || t >= s.end as f64);
                let angle = value("rotation", 0.);
                let rot_x = value("rot_x", 0.);
                let rot_y = value("rot_y", 0.);
                let z = value("z", 0.);
                let uni = value("scale", 1.);
                let sx = uni * value("scale_x", 1.);
                let sy = uni * value("scale_y", 1.);
                let shx = value("shear_x", 0.);
                let shy = value("shear_y", 0.);
                let matrix = mat_mul(base.matrix, local_matrix(angle, sx, sy, shx, shy));
                let combined_scale = base.scale * uni;
                let own_alpha = if hidden { 0. } else { value("opacity", 1.) };
                let parent_local_alpha = if parent_composite {
                    if base.opacity == 0. { 0. } else { 1. }
                } else {
                    base.local_opacity
                };
                let local_pos = n.position(eval_t);
                let (joint, world_z) = if base.rot_x.abs() > 1e-6 || base.rot_y.abs() > 1e-6 {
                    let ax = base.matrix[0] * local_pos[0] + base.matrix[1] * local_pos[1];
                    let ay = base.matrix[2] * local_pos[0] + base.matrix[3] * local_pos[1];
                    let az = z * base.scale;
                    let (sx_r, cx_r) = base.rot_x.to_radians().sin_cos();
                    let (sy_r, cy_r) = base.rot_y.to_radians().sin_cos();
                    // Apply RotX then RotY (matches Camera3DView::node_local_to_world: R_y * R_x)
                    let y1 = cx_r * ay - sx_r * az;
                    let z1 = sx_r * ay + cx_r * az;
                    let rx = cy_r * ax + sy_r * z1;
                    let ry = y1;
                    let rz = -sy_r * ax + cy_r * z1;
                    ([base.joint[0] + rx, base.joint[1] + ry], base.z + rz)
                } else {
                    (base.map(local_pos), base.z + z * base.scale)
                };
                base = Pose {
                    joint,
                    z: world_z,
                    angle: base.angle + angle,
                    rot_x: base.rot_x + rot_x,
                    rot_y: base.rot_y + rot_y,
                    scale: combined_scale,
                    opacity: if hidden { 0. } else { base.opacity * own_alpha },
                    local_opacity: parent_local_alpha * own_alpha,
                    matrix,
                    step_frames: step,
                };
                let eff = base.effective_scale();
                anyhow::ensure!(
                    eff.is_finite()
                        && base.scale.is_finite()
                        && eff <= 1e6
                        && base.scale.abs() <= 1e6,
                    "combined scale out of bounds for {}",
                    n.id
                );
                result[j] = base;
                ready[j] = true;
            }
        }
        Ok(result)
    }
}
