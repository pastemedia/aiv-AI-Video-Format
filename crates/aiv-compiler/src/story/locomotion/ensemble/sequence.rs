//! Lower a connected ensemble performance to ordinary seekable tracks.
use super::*;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::story) struct Plan {
    cast: Option<Vec<String>>,
    #[serde(skip)]
    absent: BTreeSet<String>,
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
    Give {
        pass: String,
    },
    SitDown {
        sit: String,
    },
    StandUp {
        stand: String,
    },
    Arrival {
        enter: String,
    },
    Departure {
        exit: String,
    },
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
            Self::Action(_)
            | Self::Arrival { .. }
            | Self::Departure { .. }
            | Self::Give { .. }
            | Self::SitDown { .. }
            | Self::StandUp { .. } => 1600,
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
    Sit,
    Stand,
    Enter,
    Exit,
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
    cast: Vec<String>,
    present: Vec<bool>,
    seated: Vec<bool>,
    costumes: Vec<Option<String>>,
    object: Option<Layer>,
    owner: usize,
    close: bool,
    floor: f64,
}

impl Memory {
    pub(super) fn len(&self) -> usize {
        self.cast.len()
    }
}
const TICKS: u64 = 16;
fn gap(close: bool) -> f64 {
    if close { 108. } else { 300. }
}
// An actor whose first crossing is an entrance starts outside the frame,
// even when that entrance occurs after a location cut.
pub(super) fn initial_positions(scenes: &mut [Scene]) {
    let mut first = std::collections::BTreeMap::new();
    let mut all = false;
    for scene in scenes.iter_mut().rev() {
        let Some(plan) = scene.sequence.as_mut() else {
            first.clear();
            all = false;
            continue;
        };
        for cue in plan.actions.iter().rev() {
            match cue {
                CueLine::Arrival { enter } => {
                    first.insert(enter.clone(), true);
                }
                CueLine::Departure { exit } => {
                    first.insert(exit.clone(), false);
                }
                CueLine::Action(b @ (Enter | Exit)) => {
                    first.clear();
                    all = *b == Enter;
                }
                _ => {}
            }
        }
        if !plan.resume {
            if let Some(cast) = &plan.cast {
                plan.absent = cast
                    .iter()
                    .filter(|id| first.get(*id).copied().unwrap_or(all))
                    .cloned()
                    .collect();
            }
            first.clear();
            all = false;
        }
    }
}

// Resolve recordings before any other pass derives keys from scene length.
pub(in crate::story) fn time_voices(
    story: &mut Story,
    voices: &mut Assets,
    load: &mut impl FnMut(&str) -> Result<Vec<u8>>,
) -> Result<()> {
    let mut budget = voices.values().map(Vec::len).sum::<usize>();
    let mut lengths = std::collections::BTreeMap::new();
    let mut length = |alias: &String| -> Result<u64> {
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
        Ok(lengths[alias])
    };
    for scene in &mut story.scenes {
        crate::story::performance::time(scene, &mut length)?;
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
            *clip_ms = Some(length(alias)?);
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
            ensure!(
                (2..=6).contains(&cast.len()),
                "sequence requires 2–6 actors"
            );

            ensure!(
                self.object.is_none() || self.absent.is_empty(),
                "entrances need free hands"
            );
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
                seated: vec![false; cast.len()],
                present: cast.iter().map(|id| !self.absent.contains(id)).collect(),
                costumes: vec![None; cast.len()],
                cast,
                object,
                owner,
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
        let count = memory.cast.len();
        let pair = count == 2;
        let scale = (w / if pair { 880. } else { count as f64 * 254. }).min(memory.floor / 450.);
        scalar(2, scale)?;
        let mid = w / 2.;
        let y = memory.floor - 190. * scale;
        let side = |i: usize| if 2 * i < count { 1. } else { -1. };
        let slot = |i: usize, close: bool, present: bool| {
            let offset = if !present {
                // Queue the inner actors nearest the edge so paths do not cross.
                let rank = if side(i) > 0. {
                    count.div_ceil(2) - 1 - i
                } else {
                    i - count.div_ceil(2)
                };
                -side(i) * (mid / scale + 145. + rank as f64 * 205.)
            } else if pair {
                -side(i) * gap(close)
            } else {
                (i as f64 - (count - 1) as f64 / 2.) * if close { 205. } else { 254. }
            };
            [mid + offset * scale, y]
        };
        let mut actors: Vec<_> = (0..count)
            .map(|i| Layer {
                kind: "character".into(),
                id: Some(memory.cast[i].clone()),
                character: Some(memory.cast[i].clone()),
                wardrobe: memory.costumes[i].clone(),
                center: Some(slot(i, memory.close, memory.present[i])),
                scale: Some(scale),
                facing: Some(if i == 0 {
                    Facing::Right
                } else if i == count - 1 {
                    Facing::Left
                } else if i * 2 + 1 == count || memory.object.is_some() {
                    Facing::Front
                } else if side(i) > 0. {
                    Facing::ThreeRight
                } else {
                    Facing::ThreeLeft
                }),
                expression: Some("happy".into()),
                look_at: if pair {
                    Some(motion::Target::Eyes(memory.cast[1 - i].clone()))
                } else {
                    None
                },
                ..Default::default()
            })
            .collect();
        let mut chairs: Vec<_> = memory
            .seated
            .iter()
            .map(|&v| v.then_some(memory.close))
            .collect();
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
            let mut recipient = None;
            let mut crossing = None;
            let (beat, speaking) = match cue {
                CueLine::Arrival { enter } => {
                    crossing = Some(enter);
                    (Enter, None)
                }
                CueLine::Departure { exit } => {
                    crossing = Some(exit);
                    (Exit, None)
                }
                CueLine::Give { pass } => {
                    recipient = Some(pass);
                    (Pass, None)
                }
                CueLine::SitDown { sit } => {
                    crossing = Some(sit);
                    (Sit, None)
                }
                CueLine::StandUp { stand } => {
                    crossing = Some(stand);
                    (Stand, None)
                }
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
                    ensure!(memory.present[index], "{speaker} cannot speak offstage");
                    for (i, listener) in actors.iter_mut().enumerate() {
                        if i == index || !memory.present[i] {
                            continue;
                        }
                        let delay = if pair { 0 } else { i as u64 % 4 };
                        listener.expressions.push(rig::Expression {
                            at: time(6 + delay) as f64 / 1000.,
                            name: pose.response().into(),
                        });
                        listener.expressions.push(rig::Expression {
                            at: time(14) as f64 / 1000.,
                            name: "happy".into(),
                        });
                    }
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
                        duration: voice
                            .is_none()
                            .then_some((time(15) - start).clamp(40, 12000) as f64 / 1000.),
                    });
                    (Talk, Some((index, pose)))
                }
            };
            let mut seated = memory.seated.clone();
            if matches!(beat, Sit | Stand) {
                let sitting = beat == Sit;
                for (i, id) in memory.cast.iter().enumerate() {
                    if memory.present[i] && crossing.as_ref().is_none_or(|who| who == id) {
                        seated[i] = sitting;
                        if sitting {
                            ensure!(
                                chairs[i].is_none_or(|close| close == memory.close),
                                "use a new scene to reposition a chair"
                            );
                            chairs[i] = Some(memory.close);
                        }
                    }
                }
                ensure!(
                    seated != memory.seated,
                    "sit or stand needs an onstage actor changing posture"
                );
            } else if matches!(beat, Meet | Part | Pass | Handshake | Enter | Exit) {
                ensure!(
                    !memory.seated.contains(&true),
                    "stand before moving or exchanging an object"
                );
            }
            let receiver = if beat == Pass {
                let i = if let Some(id) = recipient {
                    memory
                        .cast
                        .iter()
                        .position(|name| name == &id)
                        .context("unknown pass recipient")?
                } else {
                    ensure!(pair, "name a group recipient with pass");
                    1 - memory.owner
                };
                ensure!(i.abs_diff(memory.owner) == 1, "pass to an adjacent actor");
                i
            } else {
                memory.owner
            };
            if !pair {
                let focus = speaking
                    .map(|(i, _)| i)
                    .or((beat == Pass).then_some(receiver));
                for (i, actor) in actors.iter_mut().enumerate() {
                    let target = focus.map(|f| {
                        if f != i {
                            f
                        } else {
                            (0..count)
                                .filter(|j| *j != i && memory.present[*j])
                                .min_by_key(|j| j.abs_diff(i))
                                .unwrap_or(i)
                        }
                    });
                    let x = target.map_or(0., |j| (j as f64 - i as f64).clamp(-1., 1.) * 0.85);
                    let down = if beat == Pass {
                        0.8
                    } else {
                        target.map_or(0., |j| {
                            (f64::from(u8::from(seated[j])) - f64::from(u8::from(seated[i]))) * 0.5
                        })
                    };
                    actor
                        .facial
                        .get_or_insert_with(Default::default)
                        .glance(start, end, x, down);
                }
            }
            let mut next = memory.present.clone();
            if matches!(beat, Enter | Exit) {
                ensure!(object.is_none(), "entrances and exits need free hands");
                let entering = beat == Enter;
                if let Some(name) = crossing {
                    let i = memory
                        .cast
                        .iter()
                        .position(|id| id == &name)
                        .with_context(|| format!("unknown actor {name}"))?;
                    next[i] = entering;
                } else {
                    next.fill(entering);
                }
                ensure!(next != memory.present, "duplicate entrance or exit");
            }
            ensure!(
                beat != Handshake || (pair && memory.present.iter().all(|b| *b)),
                "handshake needs two actors onstage"
            );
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
                    let focus = (slot(memory.owner, true, true)[0]
                        + slot(if beat == Handshake { 1 } else { receiver }, true, true)[0])
                        / 2.;
                    s.cuts
                        .push((time(start), Shot::Detail([focus, y + 20. * scale], scale)));
                    s.cuts.push((time(TICKS), Shot::Wide));
                }
                Meet | Part | Enter | Exit | Sit | Stand => s.cuts.push((time(0), Shot::Wide)),
                _ => {}
            }
            if beat == React {
                for (i, l) in actors.iter_mut().enumerate() {
                    if !memory.present[i] {
                        continue;
                    }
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
                    let origin = slot(i, memory.close, memory.present[i]);
                    let target = slot(i, close, next[i]);
                    let dx = (target[0] - origin[0]) / scale;
                    let crossing = memory.present[i] != next[i];
                    if crossing && k == 1 {
                        // Hold the previous view until the exit actually starts.
                        if !next[i]
                            && start > 0
                            && l.turns
                                .last()
                                .is_none_or(|turn| turn.at < start as f64 / 1000.)
                        {
                            l.turns.push(Turn {
                                at: start as f64 / 1000.,
                                facing: l.facing.unwrap(),
                            });
                        }
                        let face = if dx > 0. { Facing::Right } else { Facing::Left };
                        l.turns.push(Turn {
                            at: time(3) as f64 / 1000.,
                            facing: face,
                        });
                        if next[i] && i != 0 && i != count - 1 {
                            l.turns.push(Turn {
                                at: time(16) as f64 / 1000.,
                                facing: l.facing.unwrap(),
                            });
                        }
                    }
                    let mut p = if dx != 0. {
                        let steps = if crossing {
                            (dx.abs() / 85.).ceil().clamp(3., 10.) as usize
                        } else {
                            4
                        };
                        step(
                            Action::Walk,
                            [dx, 0.],
                            steps,
                            walk,
                            if crossing { dx.signum() } else { dir },
                        )
                    } else {
                        Sample::default()
                    };
                    let sit_amount = match (memory.seated[i], seated[i]) {
                        (true, true) => 1.,
                        (false, true) => smooth(t),
                        (true, false) => 1. - smooth(t),
                        _ => 0.,
                    };
                    if sit_amount > 0. {
                        p = p.mix(posture(Action::Sit, dir), sit_amount);
                    }
                    let holder = i == memory.owner;
                    let mut hand = [58., 36.];
                    match beat {
                        Pass if !pair => {}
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
                                (count as f64 * t - i as f64).clamp(0., 1.)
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
                    if !pair && object.is_some() && (holder || i == receiver) {
                        let rest = |j: usize| {
                            if j == 0 {
                                58.
                            } else if j == count - 1 {
                                -58.
                            } else {
                                0.
                            }
                        };
                        let mut x = rest(memory.owner);
                        let mut dy = 36.;
                        let mut weight = if holder { 1. } else { 0. };
                        let mut free = 1.;
                        if beat == Pass && (!approach || walk >= 1.) {
                            let distance = (receiver as f64 - memory.owner as f64) * 205.;
                            let a = smooth((u - 0.08) / 0.36);
                            let b = smooth((u - 0.56) / 0.36);
                            x = lerp(lerp(x, distance / 2., a), distance + rest(receiver), b);
                            dy -= 18. * (a - b);
                            weight = if holder {
                                1. - smooth((u - 0.56) / 0.18)
                            } else {
                                smooth((u - 0.26) / 0.18)
                            };
                            free = if holder { 1. - a } else { b };
                            if !holder {
                                x -= distance;
                            }
                        }
                        hand = [x * dir, dy];
                        if i == 0 || i == count - 1 {
                            reach(&mut p, dir, hand, weight);
                        } else {
                            for (arm, sign) in [-1., 1.].into_iter().enumerate() {
                                let w = if x * sign < 0. { free } else { 1. };
                                p.arms[arm] = blend(
                                    p.arms[arm],
                                    motion::solve([x - sign * 62., dy + 26.], sign),
                                    weight * w,
                                );
                            }
                        }
                    }
                    if holder && let Some(prop) = &mut object {
                        if pair && (beat != Pass || (approach && walk < 1.)) {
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
                    if at == 0 && memory.seated[i] {
                        p.emit(l, origin, scale, at, dir);
                        l.center = l.keys.pop().unwrap().center;
                    } else if at == 0 {
                        l.stride_frames.push(Frame {
                            arms: p.arms,
                            ..Default::default()
                        })
                    } else {
                        p.emit(l, origin, scale, at, dir);
                    }
                }
            }
            memory.seated = seated;
            memory.present = next;
            memory.close = close;
            if beat == Pass {
                memory.owner = receiver;
            }
        }
        for (i, needed) in chairs.into_iter().enumerate() {
            if let Some(close) = needed {
                s.layers.push(Layer {
                    kind: "prop".into(),
                    prop: Some(props::Kind::Chair),
                    id: Some(format!("seat{}", i + 1)),
                    center: Some([
                        slot(i, close, true)[0] - 58. * side(i) * scale,
                        memory.floor - 67.5 * scale,
                    ]),
                    size: Some([106. * scale, 135. * scale]),
                    ..Default::default()
                });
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
