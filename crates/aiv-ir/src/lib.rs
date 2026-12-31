use serde::{Deserialize, Serialize};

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
}

pub type Point = [f64; 2];
#[derive(Serialize, Debug)]
pub struct Movie {
    pub title: String,
    pub size: [u32; 2],
    pub fps: [u32; 2],
    pub duration: u64,
    pub scenes: Vec<Scene>,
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
    pub moves: Vec<Motion>,
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub tracks: std::collections::BTreeMap<String, Track>,
}
#[derive(Serialize, Debug)]
pub struct Track {
    pub initial: f64,
    pub keys: Vec<Key>,
}
#[derive(Serialize, Debug)]
pub struct Key {
    pub start: u64,
    pub end: u64,
    pub from: f64,
    pub to: f64,
    pub smooth: bool,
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
        k.from + (k.to - k.from) * if k.smooth { u * u * (3. - 2. * u) } else { u }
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
}
#[derive(Serialize, Debug)]
pub struct Motion {
    pub start: u64,
    pub end: u64,
    pub from: Point,
    pub to: Point,
    pub smooth: bool,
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
            let u = if m.smooth { u * u * (3. - 2. * u) } else { u };
            return std::array::from_fn(|i| m.from[i] + (m.to[i] - m.from[i]) * u);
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

/// Scene-space location of a joint. Descendants live in its local coordinates.
#[derive(Clone, Copy, Debug)]
pub struct Pose {
    pub joint: Point,
    pub angle: f64,
    pub scale: f64,
    pub opacity: f64,
}
impl Pose {
    pub fn map(&self, [x, y]: Point) -> Point {
        let (s, c) = self.angle.to_radians().sin_cos();
        [
            self.joint[0] + self.scale * (c * x - s * y),
            self.joint[1] + self.scale * (s * x + c * y),
        ]
    }
}
impl Scene {
    /// Resolve parents independently of layer order. Memoize shared ancestors.
    pub fn poses(&self, t: f64) -> anyhow::Result<Vec<Pose>> {
        use std::collections::BTreeMap;
        let names: BTreeMap<_, _> = self
            .nodes
            .iter()
            .enumerate()
            .map(|(i, n)| (n.id.as_str(), i))
            .collect();
        let root = Pose {
            joint: [0., 0.],
            scale: 1.,
            angle: 0.,
            opacity: 1.,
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
                let value = |k: &str, d: f64| n.tracks.get(k).map_or(d, |track| track.at(t));
                let hidden = n
                    .span
                    .as_ref()
                    .is_some_and(|s| t < s.start as f64 || t >= s.end as f64);
                base = Pose {
                    joint: base.map(n.position(t)),
                    angle: base.angle + value("rotation", 0.),
                    scale: base.scale * value("scale", 1.),
                    opacity: if hidden {
                        0.
                    } else {
                        base.opacity * value("opacity", 1.)
                    },
                };
                anyhow::ensure!(
                    (1e-8..=1e6).contains(&base.scale),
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
