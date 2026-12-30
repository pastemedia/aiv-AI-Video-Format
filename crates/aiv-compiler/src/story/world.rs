//! Scene direction is resolved during authoring. Only ordinary tracks travel to the player.
use super::*;
mod scenery;

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Layout {
    Row,
    Grid,
    Auto,
}
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Weather {
    Clear,
    Rain,
    Snow,
}
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Landscape {
    Forest,
    Mountains,
    City,
    Harbor,
    Street,
    Library,
    Cafe,
    Classroom,
    Lounge,
}
impl Landscape {
    fn indoor(self) -> bool {
        matches!(
            self,
            Self::Library | Self::Cafe | Self::Classroom | Self::Lounge
        )
    }
}
#[derive(Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Time {
    #[default]
    Day,
    Sunset,
    Night,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Environment {
    id: String,
    landscape: Landscape,
    style: Option<String>,
    #[serde(default)]
    time: Time,
    #[serde(default)]
    seed: u32,
    component: Option<String>,
    crowd: Option<u32>,
    weather: Option<Weather>,
    wind: Option<f64>,
}

pub(super) fn prepare(story: &mut Story, size: [u32; 2]) -> Result<()> {
    ensure!(story.environments.len() <= 64, "maximum 64 environments");
    let mut ids = BTreeSet::new();
    for e in &story.environments {
        ensure!(
            ids.insert(name(Some(&e.id), "", 0)?),
            "duplicate environment {}",
            e.id
        );
        if let Some(id) = &e.style {
            ensure!(
                matches!(e.landscape, Landscape::Street),
                "environment style requires street"
            );
            props::palette(&story.styles, story.illustration, Some(id))?;
        }
        validate(e.crowd, e.wind)?;
    }
    let mut artwork = std::collections::BTreeMap::new();
    let mut clock = 0;
    let mut total = 0;
    for (i, s) in story.scenes.iter_mut().enumerate() {
        let env = s
            .environment
            .as_ref()
            .map(|id| {
                story
                    .environments
                    .iter()
                    .find(|e| e.id == *id)
                    .with_context(|| format!("unknown environment {id}"))
            })
            .transpose()?;
        validate(s.crowd, s.wind)?;
        let canvas = size.map(f64::from);
        ensure!(s.layers.len() <= 4096, "story exceeds 4096 expanded layers");
        if let Some(layout) = s.layout {
            arrange(&mut s.layers, canvas, layout);
        }
        let len = ms(s.duration)?;
        scenery::build(s, env, canvas, clock, len, story.illustration, &mut artwork)
            .with_context(|| format!("scenes[{i}].environment"))?;
        clock += len;
        total += s.layers.len() + s.carry.len();
        ensure!(total <= 4096, "story exceeds 4096 expanded layers");
    }
    story
        .art
        .extend(artwork.into_iter().map(|(id, svg)| Artwork {
            id,
            svg: Some(svg),
            png: None,
        }));
    Ok(())
}
fn validate(crowd: Option<u32>, wind: Option<f64>) -> Result<()> {
    ensure!(crowd.unwrap_or(0) <= 32, "crowd must be 0–32");
    ensure!(
        (-1.0..=1.).contains(&wind.unwrap_or(0.)),
        "wind must be -1 to 1"
    );
    Ok(())
}

// Conservative sizes for the standard rig and text. Components use the rig estimate.
pub(super) fn extent(l: &Layer) -> [f64; 2] {
    if let Some(r) = l.radius {
        return [2. * r; 2];
    }
    if let Some(size) = l.size {
        return size;
    }
    if let Some(k) = l.prop {
        return k.size(l.floors);
    }
    if let Some(text) = &l.text {
        let font = l.font.unwrap_or(48.);
        let lines = text.split('\n');
        let width = lines.clone().map(|x| x.chars().count()).max().unwrap_or(1);
        return [
            width as f64 * (font * 0.76 + l.typography.as_ref().map_or(0., |v| v.tracking.abs())),
            lines.count() as f64 * font * 1.3,
        ];
    }
    [350., 380.]
}
fn arrange(layers: &mut [Layer], [w, h]: [f64; 2], layout: Layout) {
    // In auto mode reserve the starting bounds of placed subjects. Large
    // backdrop layers and parent-local coordinates do not occupy layout cells.
    let mut obstacles = Vec::new();
    if matches!(layout, Layout::Auto) {
        for l in layers.iter().filter(|l| {
            l.parent.is_none() && !matches!(l.kind.as_str(), "light" | "group" | "particles")
        }) {
            if let Some([x, y]) = l.center {
                let [a, b] = extent(l).map(|v| v * l.scale.unwrap_or(1.) * 0.5);
                if a * b < w * h * 0.16 {
                    obstacles.push([x - a, y - b, x + a, y + b]);
                }
            }
        }
    }
    let mut items: Vec<_> = layers
        .iter_mut()
        .filter(|l| {
            l.parent.is_none()
                && !l.fixed
                && l.center.is_none()
                && l.placement.is_none()
                && l.path.is_none()
                && l.walk_path.is_none()
                && !matches!(l.kind.as_str(), "particles" | "light" | "group")
        })
        .collect();
    let n = items.len();
    if n == 0 {
        return;
    }
    let cols = match layout {
        Layout::Row => n,
        Layout::Grid => (n as f64).sqrt().ceil() as usize,
        Layout::Auto => (1..=n.min(64))
            .max_by(|a, b| {
                let fit = |cols: usize| (w / cols as f64).min(h / n.div_ceil(cols) as f64);
                fit(*a).total_cmp(&fit(*b))
            })
            .unwrap(),
    };
    let rows = n.div_ceil(cols);
    let dx = w * 0.9 / cols as f64;
    let dy = h * 0.8 / rows as f64;
    for (i, l) in items.iter_mut().enumerate() {
        let row = i / cols;
        let count = cols.min(n - row * cols);
        let cx = w * 0.5 + ((i % cols) as f64 + 0.5 - count as f64 * 0.5) * dx;
        let cy = h * 0.5 + (row as f64 + 0.5 - rows as f64 * 0.5) * dy;
        let mut cell = [cx - dx / 2., cy - dy / 2., cx + dx / 2., cy + dy / 2.];
        let [x, y] = extent(l);
        let fit =
            |[left, top, right, bottom]: [f64; 4]| ((right - left) / x).min((bottom - top) / y);
        for &[a, b, c, d] in &obstacles {
            let [left, top, right, bottom] = cell;
            if c <= left || a >= right || d <= top || b >= bottom {
                continue;
            }
            // Keep the remaining rectangle with the largest usable subject scale.
            let candidates = [
                [left, top, a, bottom],
                [c, top, right, bottom],
                [left, top, right, b],
                [left, d, right, bottom],
            ];
            if let Some(best) = candidates
                .into_iter()
                .filter(|r| fit(*r) > 0.)
                .max_by(|a, b| fit(*a).total_cmp(&fit(*b)))
            {
                cell = best;
            }
        }
        l.center = Some([(cell[0] + cell[2]) / 2., (cell[1] + cell[3]) / 2.]);
        let scale = l.scale.unwrap_or(1.);
        if (0.001..=100.).contains(&scale) && x > 0. && y > 0. {
            l.scale = Some(scale.min(0.9 * fit(cell)).max(0.001));
        }
    }
}

// Copy terminal world transforms, never the previous shot's sound or performance tracks.
pub(super) fn carry(scene: &mut Scene, previous: Option<&Scene>) -> Result<()> {
    let mut ids = BTreeSet::new();
    for id in &scene.carry {
        ensure!(ids.insert(id), "duplicate carry {id}");
        let prev = previous.context("carry needs a previous scene")?;
        let mut l = prev
            .layers
            .iter()
            .find(|l| l.id.as_ref() == Some(id))
            .with_context(|| format!("unknown previous layer {id}"))?
            .clone();
        ensure!(
            l.parent.is_none()
                && l.count.unwrap_or(1) == 1
                && l.mask.is_none()
                && !matches!(l.kind.as_str(), "group" | "particles"),
            "carry needs one unmasked root subject"
        );
        for k in l.keys.drain(..) {
            l.center = k.center.or(l.center);
            l.scale = k.scale.or(l.scale);
            l.rotation = k.rotation.or(l.rotation);
            l.opacity = k.opacity.or(l.opacity);
        }
        for beat in l.beats.drain(..) {
            l.head = beat.head.or(l.head);
            l.pose = beat.pose.or(l.pose);
        }
        if let Some(last) = l.expressions.pop() {
            l.expression = Some(last.name)
        }
        l.expressions.clear();
        if let Some((_, g)) = l.hand_cues.pop() {
            l.gesture = Some(g);
        }
        l.hand_cues.clear();
        locomotion::carry(&mut l);
        l.drive = Default::default();
        l.action = None;
        l.fade = None;
        l.start = None;
        l.end = None;
        l.delay = None;
        l.parallax = if scene.camera.is_some() {
            l.parallax
        } else {
            None
        };
        if let Some(t) = &mut l.typography {
            t.reveal = None;
            t.seconds = None;
        }
        scene.layers.push(l);
    }
    Ok(())
}
