//! Lower a short script into ordinary independent shots before storyboard expansion.
use super::*;
mod action;
mod performance;
use performance::{Emotion, Style};
use std::collections::BTreeMap;

#[derive(Deserialize)]
#[serde(untagged)]
pub(super) enum Script {
    Text(String),
    Directed(Director),
}
#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Director {
    style: Option<Style>,
    cast: Option<Vec<String>>,
    environment: Option<String>,
    look: Option<String>,
    captions: Option<bool>,
    lines: Vec<Cue>,
    #[serde(default)]
    sequences: Vec<Sequence>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Sequence {
    id: String,
    lines: Vec<Cue>,
}
#[derive(Clone, Copy, Default, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Shot {
    #[default]
    Auto,
    Wide,
    Close,
    Reverse,
    Shift,
    Pair,
}
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Side {
    Left,
    Right,
}
#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Speech {
    emotion: Option<Emotion>,
    reaction: Option<Emotion>,
    speaker: String,
    text: String,
    to: Option<String>,
    voice: Option<String>,
    phonemes: Option<String>,
    expression: Option<String>,
    duration: Option<f64>,
    #[serde(default)]
    shot: Shot,
}
#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum Cue {
    Line(String),
    Pick {
        pick: String,
        prop: String,
        duration: Option<f64>,
    },
    Place {
        place: String,
        prop: String,
        duration: Option<f64>,
    },
    Give {
        give: String,
        prop: String,
        to: String,
        duration: Option<f64>,
    },
    Drive {
        drive: String,
        vehicle: action::Vehicle,
        duration: Option<f64>,
    },
    Change {
        change: String,
        outfit: Option<rig::human::Outfit>,
        wardrobe: Option<String>,
        shirt: Option<String>,
        duration: Option<f64>,
    },
    Speak(Speech),
    Enter {
        enter: String,
        side: Option<Side>,
        duration: Option<f64>,
    },
    Exit {
        exit: String,
        side: Option<Side>,
        duration: Option<f64>,
    },
    Reaction {
        focus: String,
        expression: Option<String>,
        duration: Option<f64>,
    },
    Reuse {
        r#use: String,
    },
}
impl Cue {
    fn parse_line(line: &str) -> Result<Self> {
        let line = line.trim();
        if let Some((who, text)) = line.split_once(':') {
            return Ok(Self::Speak(Speech {
                speaker: who.trim().into(),
                text: text.trim().into(),
                ..Default::default()
            }));
        }
        if let Some(id) = line.strip_prefix("ENTER ") {
            return Ok(Self::Enter {
                enter: id.trim().into(),
                side: None,
                duration: None,
            });
        }
        if let Some(id) = line.strip_prefix("EXIT ") {
            return Ok(Self::Exit {
                exit: id.trim().into(),
                side: None,
                duration: None,
            });
        }
        bail!("expected Name: speech, ENTER Name or EXIT Name")
    }
    fn actor(&self) -> &str {
        match self {
            Self::Speak(s) => &s.speaker,
            Self::Pick { pick, .. } => pick,
            Self::Give { give, .. } => give,
            Self::Place { place, .. } => place,
            Self::Drive { drive, .. } => drive,
            Self::Change { change, .. } => change,
            Self::Enter { enter, .. } => enter,
            Self::Exit { exit, .. } => exit,
            Self::Reaction { focus, .. } => focus,
            _ => unreachable!("only expanded cues have actors"),
        }
    }
    fn normalize(&mut self) -> Result<()> {
        if let Self::Line(text) = self {
            *self = Self::parse_line(text)?;
        }
        if let Self::Speak(s) = self {
            ensure!(
                s.emotion.is_none() || s.expression.is_none(),
                "choose emotion or expression"
            );
            ensure!(
                s.reaction.is_none()
                    || matches!(s.shot, Shot::Auto | Shot::Wide | Shot::Pair | Shot::Shift),
                "reaction needs a visible listener"
            );
            ensure!(
                !s.text.trim().is_empty() && s.text.chars().count() <= 180,
                "use 1–180 characters per line"
            );
            ensure!(
                s.voice.is_none() || s.duration.is_none(),
                "voice supplies line duration"
            );
            if let Some(id) = &s.voice {
                name(Some(id), "", 0)?;
            }
        }
        if !matches!(self, Self::Reuse { .. }) {
            name(Some(self.actor()), "", 0)?;
        }
        Ok(())
    }
}
impl Director {
    fn normalize(&mut self) -> Result<()> {
        ensure!(self.sequences.len() <= 32, "maximum 32 sequences");
        let mut ids = BTreeSet::new();
        for seq in &mut self.sequences {
            ensure!(
                ids.insert(name(Some(&seq.id), "", 0)?) && (1..=100).contains(&seq.lines.len()),
                "duplicate, empty or oversized sequence {}",
                seq.id
            );
            for cue in &mut seq.lines {
                ensure!(
                    !matches!(cue, Cue::Reuse { .. }),
                    "sequences cannot contain use"
                );
                cue.normalize()
                    .with_context(|| format!("sequence {}", seq.id))?;
            }
        }
        ensure!(
            (1..=100).contains(&self.lines.len()),
            "use 1–100 screenplay lines"
        );
        for (i, c) in self.lines.iter_mut().enumerate() {
            c.normalize().with_context(|| format!("lines[{i}]"))?;
        }
        Ok(())
    }
    fn expand(&self) -> Result<Vec<&Cue>> {
        let mut result = vec![];
        for c in &self.lines {
            if let Cue::Reuse { r#use: id } = c {
                let seq = self
                    .sequences
                    .iter()
                    .find(|s| s.id == *id)
                    .with_context(|| format!("unknown sequence {id}"))?;
                result.extend(&seq.lines);
            } else {
                result.push(c);
            }
            ensure!(result.len() <= 100, "maximum 100 expanded shots");
        }
        Ok(result)
    }
}

pub(super) fn plan(
    story: &mut Story,
    script: Script,
    size: [u32; 2],
    voices: &mut Assets,
    load: &mut impl FnMut(&str) -> Result<Vec<u8>>,
) -> Result<()> {
    let mut d = match script {
        Script::Directed(d) => d,
        Script::Text(text) => Director {
            lines: text
                .lines()
                .filter(|l| !l.trim().is_empty())
                .take(101)
                .map(|l| Cue::Line(l.into()))
                .collect(),
            ..Default::default()
        },
    };
    d.normalize()?;
    let cues = d.expand()?;
    let mut cast = d.cast.clone().unwrap_or_default();
    if d.cast.is_none() {
        for c in &cues {
            if !cast.iter().any(|id| id == c.actor()) {
                cast.push(c.actor().into());
            }
            if let Cue::Give { to, .. } = c
                && !cast.contains(to)
            {
                cast.push(to.clone());
            }
        }
    }
    ensure!((1..=6).contains(&cast.len()), "use 1–6 cast members");
    let mut active = BTreeSet::new();
    let mut slots = BTreeMap::new();
    for (i, id) in cast.iter().enumerate() {
        ensure!(
            slots.insert(name(Some(id), "", 0)?, i).is_none(),
            "duplicate cast member {id}"
        );
        if !matches!(
            cues.iter().find(|c| c.actor() == id),
            Some(Cue::Enter { .. })
        ) {
            active.insert(i);
        }
        if !story.characters.iter().any(|c| c.id == *id) {
            story
                .characters
                .push(motion::Character::performer(id.clone(), i));
        }
    }
    let mut stage = Stage {
        style: d.style,
        faces: vec![None; cast.len()],
        wardrobe: cast.clone(),
        props: BTreeMap::new(),
        cast,
        slots,
        active,
        previous: None,
        size: size.map(f64::from),
    };
    let mut bytes = 0;
    for (i, cue) in cues.into_iter().enumerate() {
        let mut recorded = None;
        if let Cue::Speak(s) = cue
            && let Some(id) = &s.voice
        {
            ensure!(
                !story.art.iter().any(|a| a.id == *id) && rig::asset(id).is_none(),
                "voice conflicts with artwork"
            );
            if !voices.contains_key(id) {
                let data = load(id).with_context(|| format!("missing voice {id}"))?;
                bytes += data.len();
                ensure!(bytes <= 64 * 1024 * 1024, "voice budget exceeded");
                voices.insert(id.clone(), data);
            }
            recorded = Some(direction::envelope(&voices[id])?.len);
        }
        let mut scene = stage
            .direct(cue, i, recorded, story)
            .with_context(|| format!("screenplay shot {}", i + 1))?;
        scene.environment = d.environment.clone();
        scene.look = d.look.clone();
        scene.captions = d.captions;
        story.scenes.push(scene);
    }
    Ok(())
}

struct Stage {
    style: Option<Style>,
    faces: Vec<Option<String>>,
    wardrobe: Vec<String>,
    props: BTreeMap<String, action::Location>,
    cast: Vec<String>,
    slots: BTreeMap<String, usize>,
    active: BTreeSet<usize>,
    previous: Option<usize>,
    size: [f64; 2],
}
impl Stage {
    fn index(&self, id: &str) -> Result<usize> {
        self.slots
            .get(id)
            .copied()
            .with_context(|| format!("unknown cast member {id}"))
    }
    fn mark(&self, i: usize) -> [f64; 2] {
        let [w, h] = self.size;
        [
            w * (0.06 + 0.88 * (i as f64 + 0.5) / self.cast.len() as f64),
            h * 0.52,
        ]
    }
    fn direct(
        &mut self,
        cue: &Cue,
        index: usize,
        recorded: Option<u64>,
        story: &mut Story,
    ) -> Result<Scene> {
        let actor = self.index(cue.actor())?;
        let entering = matches!(cue, Cue::Enter { .. });
        let exiting = matches!(cue, Cue::Exit { .. });
        if entering {
            ensure!(
                self.active.insert(actor),
                "{} already on stage",
                cue.actor()
            );
        }
        ensure!(self.active.contains(&actor), "{} is offstage", cue.actor());
        if let Some(scene) = self.action(cue, index, actor, story)? {
            return Ok(scene);
        }
        let speech = if let Cue::Speak(s) = cue {
            Some(s)
        } else {
            None
        };
        let listener = if let Some(id) = speech.and_then(|s| s.to.as_deref()) {
            let i = self.index(id)?;
            ensure!(
                i != actor && self.active.contains(&i),
                "listener must be another onstage actor"
            );
            Some(i)
        } else {
            self.previous
                .filter(|i| *i != actor && self.active.contains(i))
                .or_else(|| {
                    self.active
                        .iter()
                        .copied()
                        .filter(|&i| i != actor)
                        .min_by_key(|&i| i.abs_diff(actor))
                })
        };
        let performance = speech.and_then(|s| s.performance(self.style, listener.is_some()));
        let mut dialogue = vec![];
        let (shot, duration, expression, side) = match cue {
            Cue::Enter { side, duration, .. } | Cue::Exit { side, duration, .. } => {
                (Shot::Wide, duration.unwrap_or(1.6), None, *side)
            }
            Cue::Reaction {
                duration,
                expression,
                ..
            } => (
                Shot::Close,
                duration.unwrap_or(1.2),
                expression.clone(),
                None,
            ),
            Cue::Speak(s) => {
                let len = match (recorded, s.duration) {
                    (Some(n), _) => n,
                    (_, Some(seconds)) => ms(seconds)?,
                    _ => (s.text.chars().count() as u64 * 72).clamp(1200, 12000),
                };
                ensure!(
                    (40..=12000).contains(&len),
                    "speech must last 0.04–12 seconds"
                );
                ensure!(
                    s.reaction.is_none() || listener.is_some(),
                    "reaction requires another onstage actor"
                );
                let shot = match (s.shot, performance) {
                    (Shot::Auto, _) if s.reaction.is_some() => Shot::Shift,
                    (Shot::Auto, Some((style, mood, _))) => {
                        style.shot(index, listener.is_some(), mood)
                    }
                    (Shot::Auto, _) if index == 0 => Shot::Wide,
                    (Shot::Auto, _)
                        if self
                            .previous
                            .is_some_and(|prev| prev != actor && Some(prev) == listener) =>
                    {
                        Shot::Reverse
                    }
                    (Shot::Auto, _) => Shot::Close,
                    (other, _) => other,
                };
                dialogue.push(direction::Line {
                    speaker: format!("actor_{actor}"),
                    text: s.text.clone(),
                    voice: s.voice.clone(),
                    phonemes: s.phonemes.clone(),
                    at: Some(0.1),
                    duration: recorded.is_none().then_some(len as f64 / 1000.),
                });
                self.previous = Some(actor);
                (shot, (len + 300) as f64 / 1000., s.expression.clone(), None)
            }
            _ => unreachable!(),
        };
        ensure!(
            (0.2..=12.3).contains(&duration),
            "shot must last 0.2–12.3 seconds"
        );
        let [w, h] = self.size;
        let scale = (h * 0.72 / 400.).min(w * 0.84 / self.cast.len() as f64 / 350.);
        let [x, y] = self.mark(actor);
        let facing = listener.map_or(0., |i| (self.mark(i)[0] - x).signum());
        let mut layers = vec![];
        let camera = match shot {
            Shot::Wide => None,
            Shot::Pair | Shot::Shift => {
                let other = self.mark(listener.context("pair or shift needs a listener")?);
                let z = (w * 0.85 / ((x - other[0]).abs() + scale * 330.)).min(h / (scale * 375.));
                let pair = rig::Camera::shot([(x + other[0]) / 2., y - 45. * scale], z, None);
                Some(if shot == Shot::Shift {
                    let zoom = (h / 300.).min(w / 250.) / scale;
                    pair.shift(
                        [other[0] - facing * 0.12 * w / zoom, other[1] - 75. * scale],
                        zoom,
                        duration,
                    )
                } else {
                    pair
                })
            }
            Shot::Close | Shot::Reverse => {
                if shot == Shot::Reverse {
                    ensure!(listener.is_some(), "reverse needs a listener");
                    shoulder(&mut layers, self.size, facing);
                }
                let z = (h / 300.).min(w / 250.) / scale;
                Some(rig::Camera::shot(
                    [x + facing * 0.12 * w / z, y - 75. * scale],
                    z,
                    Some(duration),
                ))
            }
            Shot::Auto => unreachable!(),
        };
        for &i in &self.active {
            if i != actor
                && (matches!(shot, Shot::Close | Shot::Reverse)
                    || matches!(shot, Shot::Pair | Shot::Shift) && Some(i) != listener)
            {
                continue;
            }
            let mark = self.mark(i);
            let target = if i == actor { listener } else { Some(actor) };
            let mut layer = Layer {
                id: Some(format!("actor_{i}")),
                kind: "character".into(),
                character: Some(self.wardrobe[i].clone()),
                center: Some(mark),
                scale: Some(scale),
                natural: true,
                expression: if i == actor { expression.clone() } else { None },
                ..Default::default()
            };
            if self.style.is_some() || performance.is_some() {
                layer.expression = layer.expression.or_else(|| self.faces[i].clone());
                if let Some((_, mood, response)) = performance {
                    if i == actor {
                        mood.play(&mut layer, duration, false, expression.as_deref());
                    } else if Some(i) == listener
                        && let Some(reaction) = response
                    {
                        reaction.play(&mut layer, duration, true, None);
                    }
                }
                self.faces[i] = layer
                    .expressions
                    .last()
                    .map(|e| e.name.clone())
                    .or_else(|| layer.expression.clone());
            }
            if let Some(j) = target {
                let p = self.mark(j);
                layer.head = Some(if j < i {
                    direction::Head::Left
                } else {
                    direction::Head::Right
                });
                layer.look_at = Some(motion::Target::Point([p[0], p[1] - 110. * scale]));
            }
            if i == actor && (entering || exiting) {
                let left = matches!(side, Some(Side::Left)) || side.is_none() && x <= w / 2.;
                let off = [
                    if left {
                        -225. * scale
                    } else {
                        w + 225. * scale
                    },
                    y,
                ];
                layer.center = None;
                layer.walk_path = Some(if entering {
                    vec![off, mark]
                } else {
                    vec![mark, off]
                });
            }
            layers.push(layer);
        }
        if exiting {
            self.active.remove(&actor);
        }
        let label = match cue {
            Cue::Enter { .. } => "enter",
            Cue::Exit { .. } => "exit",
            Cue::Reaction { .. } => "reaction",
            _ => match shot {
                Shot::Wide => "wide",
                Shot::Close => "close",
                Shot::Reverse => "reverse",
                Shot::Pair => "pair",
                Shot::Shift => "shift",
                Shot::Auto => unreachable!(),
            },
        };
        let mut interactions = vec![];
        self.dress_set(&mut layers, &mut interactions, scale, duration);
        Ok(Scene {
            interactions,
            id: Some(format!("shot{}_{label}", index + 1)),
            duration,
            dialogue,
            camera,
            input_layers: Some(layers),
            ..Default::default()
        })
    }
}

// A fixed foreground silhouette suggests the listener's shoulder in 2D.
// Swapping speaking sides preserves the axis and reverses the eyeline.
fn shoulder(layers: &mut Vec<Layer>, [w, h]: [f64; 2], side: f64) {
    let edge = w * (0.5 + side * 0.5);
    let unit = w.min(h);
    for (id, y, width, height) in [
        ("shoulder", 0.98, 0.87, 0.75),
        ("silhouette", 0.43, 0.53, 0.68),
    ] {
        layers.push(Layer {
            id: Some(id.into()),
            kind: "ellipse".into(),
            center: Some([edge + side * unit * 0.09, y * h]),
            size: Some([unit * width, h * height]),
            color: Some("#111832".into()),
            fixed: true,
            depth: 100,
            opacity: Some(0.94),
            ..Default::default()
        });
    }
}
