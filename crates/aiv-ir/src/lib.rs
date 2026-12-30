use serde::Serialize;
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
        if t >= k.end as f64 {
            return k.to;
        }
        let u = (t - k.start as f64) / (k.end - k.start) as f64;
        k.from + (k.to - k.from) * if k.smooth { u * u * (3. - 2. * u) } else { u }
    }
}
#[derive(Serialize, Debug)]
pub enum Shape {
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
            if t >= m.end as f64 {
                p = m.to;
                continue;
            }
            let u = (t - m.start as f64) / (m.end - m.start) as f64;
            let u = if m.smooth { u * u * (3. - 2. * u) } else { u };
            return std::array::from_fn(|i| m.from[i] + (m.to[i] - m.from[i]) * u);
        }
        p
    }
}
impl Movie {
    pub fn frames(&self) -> u64 {
        (self.duration * self.fps[0] as u64).div_ceil(48000 * self.fps[1] as u64)
    }
    pub fn tick(&self, frame: u64) -> f64 {
        (frame * 48000 * self.fps[1] as u64) as f64 / self.fps[0] as f64
    }
}
