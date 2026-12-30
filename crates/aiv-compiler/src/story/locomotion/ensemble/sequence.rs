//! Lower a connected two-person performance to ordinary seekable tracks.
use super::*;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::story) struct Plan {
    cast: Option<[String; 2]>,
    #[serde(default, rename = "continue")]
    resume: bool,
    object: Option<String>,
    owner: Option<String>,
    #[serde(default)]
    costumes: std::collections::BTreeMap<String, String>,
    actions: Vec<CueLine>,
}

#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum CueLine {
    Action(Beat),
    Speech {
        speaker: String,
        text: String,
        emotion: Option<String>,
        gesture: Option<Gesture>,
        voice: Option<String>,
        #[serde(skip)]
        clip_ms: Option<u64>,
    },
}
impl CueLine {
    fn weight(&self) -> u64 {
        match self {
            Self::Action(_) => 1600,
            Self::Speech { text, clip_ms, .. } => {
                clip_ms.map_or_else(|| speech_ms(text), |len| (len + 160).max(750))
            }
        }
    }
}
pub(in crate::story) fn speech_ms(text: &str) -> u64 {
    (text.chars().count() as u64 * 70 + 500).clamp(1500, 9000)
}
#[derive(Deserialize, Copy, Clone, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Beat {
    Meet,
    Talk,
    Pass,
    React,
    Handshake,
    Part,
    Wait,
}
use Beat::*;

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Gesture {
    Ask,
    Explain,
    Cheer,
    Quiet,
    Still,
}
impl Gesture {
    fn infer(mood: &str, text: &str) -> Self {
        match mood {
            "sad" | "sleepy" => Self::Quiet,
            "curious" => Self::Ask,
            "surprised" | "laugh" => Self::Cheer,
            _ if text.trim_end().ends_with(['?', '？']) => Self::Ask,
            _ if text.trim_end().ends_with(['!', '！']) => Self::Cheer,
            _ => Self::Explain,
        }
    }
    fn response(self) -> &'static str {
        match self {
            Self::Ask | Self::Explain => "curious",
            Self::Cheer => "surprised",
            Self::Quiet => "sad",
            Self::Still => "neutral",
        }
    }
    fn perform(self, p: &mut Sample, t: f64, dir: f64, speaker: bool, holding: bool) {
        if matches!(self, Self::Still) {
            return;
        }
        if !speaker {
            // Delay the response and settle before the next cue.
            let u = ((t - 0.38) / 0.54).clamp(0., 1.);
            p.tilt =
                dir * (PI * u).sin().powi(2) * if matches!(self, Self::Cheer) { -7. } else { 5. };
            return;
        }
        let envelope = (PI * t).sin().powi(2);
        let (x, y, lean, energy) = match self {
            Self::Ask => (76., -28., 9., 0.88),
            Self::Explain => (86., 12., 4., 0.82 + 0.18 * (4. * PI * t).sin()),
            Self::Cheer => (58., -90., -8., 1.),
            Self::Quiet => (42., 12., 8., 0.48),
            Self::Still => return,
        };
        p.tilt = dir * lean * envelope;
        let amount = envelope * energy;
        // Leave the prop wrist under the handoff solver's control.
        if !holding {
            reach(p, dir, [x, y], amount);
        }
        if holding || matches!(self, Self::Cheer | Self::Ask) {
            p.arms[usize::from(dir > 0.)] = [-dir * amount * (40. - y * 0.65), -dir * amount * 52.];
        }
    }
}

// Only retain the clean prop definition. Generated keys are scene-local.
pub(super) struct Memory {
    cast: [String; 2],
    costumes: [Option<String>; 2],
    object: Option<Layer>,
    owner: usize,
    close: bool,
    floor: f64,
}

const TICKS: u64 = 16;
fn gap(close: bool) -> f64 {
    if close { 108. } else { 300. }
}
fn side(i: usize) -> f64 {
    if i == 0 { 1. } else { -1. }
}

// Resolve recordings before any other pass derives keys from scene length.
pub(in crate::story) fn time_voices(
    story: &mut Story,
    voices: &mut Assets,
    load: &mut impl FnMut(&str) -> Result<Vec<u8>>,
) -> Result<()> {
    let mut budget = voices.values().map(Vec::len).sum::<usize>();
    let mut lengths = std::collections::BTreeMap::new();
    for scene in &mut story.scenes {
        let Some(plan) = &mut scene.sequence else {
            continue;
        };
        ensure!((1..=8).contains(&plan.actions.len()), "use 1–8 actions");
        let mut voiced = false;
        for cue in &mut plan.actions {
            let CueLine::Speech {
                voice: Some(alias),
                clip_ms,
                ..
            } = cue
            else {
                continue;
            };
            name(Some(alias), "", 0)?;
            if !voices.contains_key(alias) {
                let bytes = load(alias).with_context(|| format!("missing voice {alias}"))?;
                budget += bytes.len();
                ensure!(budget <= 64 * 1024 * 1024, "voice budget exceeded");
                voices.insert(alias.clone(), bytes);
            }
            if !lengths.contains_key(alias) {
                lengths.insert(
                    alias.clone(),
                    direction::envelope(&voices[alias])
                        .with_context(|| format!("voice {alias}"))?
                        .len,
                );
            }
            *clip_ms = Some(lengths[alias]);
            voiced = true;
        }
        if voiced {
            ms(scene.duration)?;
            scene.duration = plan.actions.iter().map(CueLine::weight).sum::<u64>() as f64 / 1000.;
        }
    }
    Ok(())
}

impl Plan {
    pub(super) fn stage(
        self,
        characters: &mut Vec<motion::Character>,
        s: &mut Scene,
        size: [u32; 2],
        previous: Option<Memory>,
    ) -> Result<Memory> {
        ensure!(
            s.ensemble.is_none()
                && s.choreography.is_none()
                && s.layout.is_none()
                && s.carry.is_empty(),
            "sequence controls staging, omit ensemble, choreography, layout and carry"
        );
        let duration = ms(s.duration)?;
        let n = self.actions.len() as u64;
        ensure!(
            (1..=8).contains(&n) && duration >= n * 750,
            "use 1–8 actions and allow at least 0.75s per action"
        );
        let [w, h] = size.map(f64::from);
        let mut memory = if self.resume {
            ensure!(
                self.cast.is_none() && self.object.is_none() && self.owner.is_none(),
                "continue inherits cast, object and owner"
            );
            let m = previous.context("continue requires a sequence in the preceding scene")?;
            ensure!(
                s.floor.is_none_or(|f| f == m.floor),
                "continue requires the same floor"
            );
            ensure!(
                m.object
                    .as_ref()
                    .is_none_or(|o| !s.layers.iter().any(|l| l.id == o.id)),
                "continued object already exists"
            );
            m
        } else {
            let cast = self.cast.context("sequence needs cast or continue")?;
            let owner = match self.owner {
                Some(id) => {
                    ensure!(self.object.is_some(), "owner requires object");
                    cast.iter()
                        .position(|c| *c == id)
                        .context("owner must belong to cast")?
                }
                None => 0,
            };
            ensure!(
                self.object.as_ref().is_none_or(|id| !cast.contains(id)),
                "object cannot be an actor"
            );
            let object = self.object.map(|id| take_object(s, &id)).transpose()?;
            Memory {
                cast,
                object,
                owner,
                costumes: Default::default(),
                close: !matches!(self.actions[0], CueLine::Action(Meet)),
                floor: s.floor.unwrap_or(h * 0.83),
            }
        };
        register(characters, s, &memory.cast)?;
        for (actor, outfit) in self.costumes {
            let slot = memory
                .cast
                .iter()
                .position(|id| id == &actor)
                .with_context(|| format!("unknown costume actor {actor}"))?;
            memory.costumes[slot] = if outfit == "default" {
                None
            } else {
                Some(name(Some(&outfit), "", 0)?)
            };
        }
        let scale = (w / 880.).min(memory.floor / 450.);
        scalar(2, scale)?;
        let mid = w / 2.;
        let y = memory.floor - 190. * scale;
        let base = |i, close| [mid - side(i) * gap(close) * scale, y];
        let mut actors = [0, 1].map(|i| Layer {
            kind: "character".into(),
            id: Some(memory.cast[i].clone()),
            character: Some(memory.cast[i].clone()),
            wardrobe: memory.costumes[i].clone(),
            center: Some(base(i, memory.close)),
            scale: Some(scale),
            facing: Some(if i == 0 { Facing::Right } else { Facing::Left }),
            expression: Some("happy".into()),
            look_at: Some(motion::Target::Eyes(memory.cast[1 - i].clone())),
            ..Default::default()
        });
        let mut object = memory.object.clone();
        let weighted = self
            .actions
            .iter()
            .any(|a| matches!(a, CueLine::Speech { .. }));
        ensure!(
            !weighted || s.dialogue.is_empty(),
            "sequence speech replaces scene dialogue"
        );
        let total = self.actions.iter().map(CueLine::weight).sum::<u64>();
        let mut cursor = 0;
        for (j, cue) in self.actions.into_iter().enumerate() {
            let start = duration * cursor / total;
            cursor += cue.weight();
            let end = duration * cursor / total;
            let time = |k: u64| {
                if weighted {
                    start + (end - start) * k / TICKS
                } else {
                    duration * (j as u64 * TICKS + k) / (n * TICKS)
                }
            };
            let (beat, speaking) = match cue {
                CueLine::Action(b) => (b, None),
                CueLine::Speech {
                    speaker,
                    text,
                    emotion,
                    gesture,
                    voice,
                    ..
                } => {
                    let index = memory
                        .cast
                        .iter()
                        .position(|name| name == &speaker)
                        .context("sequence speaker must belong to cast")?;
                    ensure!(
                        (1..=120).contains(&text.chars().count()) && !text.trim().is_empty(),
                        "use 1–120 characters of dialogue"
                    );
                    let mood = emotion.unwrap_or_else(|| "neutral".into());
                    ensure!(
                        rig::FACES.contains(&mood.as_str()),
                        "unknown sequence emotion {mood}"
                    );
                    let pose = gesture.unwrap_or_else(|| Gesture::infer(&mood, &text));
                    let listener = &mut actors[1 - index];
                    listener.expressions.push(rig::Expression {
                        at: time(6) as f64 / 1000.,
                        name: pose.response().into(),
                    });
                    listener.expressions.push(rig::Expression {
                        at: time(14) as f64 / 1000.,
                        name: "happy".into(),
                    });
                    let actor = &mut actors[index];
                    if start == 0 {
                        actor.expression = Some(mood)
                    } else {
                        actor.expressions.push(rig::Expression {
                            at: start as f64 / 1000.,
                            name: mood,
                        });
                    }
                    actor.expressions.push(rig::Expression {
                        at: time(15) as f64 / 1000.,
                        name: "happy".into(),
                    });
                    s.dialogue.push(direction::Line {
                        speaker,
                        text,
                        voice: voice.clone(),
                        phonemes: None,
                        at: Some(start as f64 / 1000.),
                        duration: voice.is_none().then_some((time(15) - start) as f64 / 1000.),
                    });
                    (Talk, Some((index, pose)))
                }
            };
            ensure!(beat != Pass || object.is_some(), "pass requires an object");
            ensure!(
                beat != Handshake || object.is_none(),
                "handshake needs free hands"
            );
            let close = match beat {
                Meet | Pass | Handshake => true,
                Part => false,
                _ => memory.close,
            };
            let moving = close != memory.close;

            use rig::coverage::Shot;
            match beat {
                Pass | Handshake => {
                    let start = if moving { 8 } else { 0 };
                    s.cuts
                        .push((time(start), Shot::Detail([mid, y + 20. * scale], scale)));
                    s.cuts.push((time(TICKS), Shot::Wide));
                }
                Meet | Part => s.cuts.push((time(0), Shot::Wide)),
                _ => {}
            }
            if beat == React {
                for (i, l) in actors.iter_mut().enumerate() {
                    let first = i == memory.owner;
                    for (k, name) in [
                        (
                            if first { 2 } else { 7 },
                            if first { "surprised" } else { "wink" },
                        ),
                        (if first { 9 } else { 12 }, "happy"),
                    ] {
                        l.expressions.push(rig::Expression {
                            at: time(k) as f64 / 1000.,
                            name: name.into(),
                        });
                    }
                }
            }
            // Sample each boundary only once. All beats arrive at a standing
            // pose, with the holder's wrist at the same local anchor.
            for k in 0..=TICKS {
                if j > 0 && k == 0 {
                    continue;
                }
                let t = k as f64 / TICKS as f64;
                let approach = moving && matches!(beat, Pass | Handshake);
                let walk = if approach { (2. * t).min(1.) } else { t };
                let u = if approach { (2. * t - 1.).max(0.) } else { t };
                let at = time(k);
                for (i, l) in actors.iter_mut().enumerate() {
                    let dir = side(i);
                    let origin = base(i, memory.close);
                    let mut p = if moving {
                        step(
                            Action::Walk,
                            [dir * (gap(memory.close) - gap(close)), 0.],
                            4,
                            walk,
                            dir,
                        )
                    } else {
                        Sample::default()
                    };
                    let holder = i == memory.owner;
                    let mut hand = [58., 36.];
                    match beat {
                        Pass if !approach || walk >= 1. => {
                            let [x, dy] = parcel(u);
                            hand = [108. + if holder { x } else { -x }, dy];
                            let weight = if holder {
                                1. - smooth((u - 0.56) / 0.18)
                            } else {
                                smooth((u - 0.26) / 0.18)
                            };
                            reach(&mut p, dir, hand, weight);
                        }
                        Handshake => {
                            let grip = smooth(u * 4.) * smooth((1. - u) * 4.);
                            reach(&mut p, dir, [108., 22. + 10. * (4. * PI * u).sin()], grip);
                        }
                        Talk if speaking.is_some() => {
                            let (speaker, pose) = speaking.unwrap();
                            pose.perform(&mut p, t, dir, i == speaker, holder && object.is_some());
                        }
                        Talk | React => {
                            let phase = if beat == Talk {
                                (2. * t - i as f64).clamp(0., 1.)
                            } else {
                                (2. * t - if holder { 0. } else { 0.75 }).clamp(0., 1.)
                            };
                            let amount = (PI * phase).sin().powi(2);
                            p.tilt = dir * amount * if beat == React { -9. } else { 5. };
                            if holder && object.is_some() {
                                p.arms[usize::from(dir > 0.)] =
                                    [-dir * amount * 25., -dir * amount * 65.];
                            } else {
                                reach(
                                    &mut p,
                                    dir,
                                    [86., if beat == React { -49. } else { 14. }],
                                    amount,
                                );
                            }
                        }
                        _ => {}
                    }
                    if holder && let Some(prop) = &mut object {
                        if beat != Pass || (approach && walk < 1.) {
                            reach(&mut p, dir, hand, 1.);
                        }
                        let center = Some([
                            origin[0] + (p.root[0] + dir * hand[0]) * scale,
                            y + (p.root[1] + hand[1]) * scale,
                        ]);
                        if at == 0 {
                            prop.center = center
                        } else {
                            prop.keys.push(Key {
                                center,
                                at: at as f64 / 1000.,
                                ease: Some("linear".into()),
                                ..Default::default()
                            })
                        }
                    }
                    if at == 0 {
                        l.stride_frames.push(Frame {
                            arms: p.arms,
                            ..Default::default()
                        })
                    } else {
                        p.emit(l, origin, scale, at, dir);
                    }
                }
            }
            memory.close = close;
            if beat == Pass {
                memory.owner = 1 - memory.owner;
            }
        }
        s.layers.extend(actors);
        s.layers.extend(object);
        Ok(memory)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn continuation_remembers_spacing_and_the_current_holder() {
        let mut story:Story=serde_json::from_str(r#"{"title":"Round trip","scenes":[
 {"duration":3,"floor":520,"layers":[{"id":"ball","kind":"circle","radius":20}],"sequence":{"cast":["A","B"],"object":"ball","owner":"B","actions":["pass","part"]}},
 {"duration":3,"sequence":{"continue":true,"actions":["wait","pass"]}},
 {"duration":2,"sequence":{"continue":true,"actions":["react"]}}]}"#).unwrap();
        story.scenes = story.input_scenes.take().unwrap();
        templates::expand(&mut story).unwrap();
        super::super::prepare(&mut story, [1280, 720]).unwrap();
        for scenes in story.scenes.windows(2) {
            for (before, after) in scenes[0].layers.iter().zip(&scenes[1].layers) {
                assert_eq!(before.id, after.id);
                let a = before.keys.last().unwrap().center.unwrap();
                let b = after.center.unwrap();
                assert!((a[0] - b[0]).hypot(a[1] - b[1]) < 1e-8);
                if before.kind == "character" {
                    assert_eq!(
                        before.stride_frames.last().unwrap().arms,
                        after.stride_frames.first().unwrap().arms
                    );
                }
            }
        }
        let ball = |i: usize| story.scenes[i].layers[2].center.unwrap()[0];
        assert!(ball(0) > 640. && ball(1) < 640. && ball(2) > 640.);
        assert_eq!(story.scenes[2].layers[1].expressions[0].name, "surprised");
    }
}
