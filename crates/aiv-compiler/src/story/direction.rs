//! Scene direction lowers to ordinary editable AIV tracks, spans and audio clips.
use super::*;
type Point = [f64; 2];
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Line {
    pub speaker: String,
    pub text: String,
    pub voice: Option<String>,
    pub phonemes: Option<String>,
    pub at: Option<f64>,
    pub duration: Option<f64>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Interaction {
    actor: String,
    object: String,
    hand: Hand,
    at: f64,
    until: f64,
    to: Option<Point>,
}
impl Interaction {
    pub(super) fn grip(
        actor: usize,
        object: &str,
        right: bool,
        at: f64,
        until: f64,
        to: Option<Point>,
    ) -> Self {
        Self {
            actor: format!("actor_{actor}"),
            object: object.into(),
            hand: if right { Hand::Right } else { Hand::Left },
            at,
            until,
            to,
        }
    }
}
#[derive(Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Hand {
    Left,
    Right,
}
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Pose {
    Stand,
    #[serde(rename = "leanLeft")]
    LeanLeft,
    #[serde(rename = "leanRight")]
    LeanRight,
    Shrug,
    Stretch,
    Cheer,
    Crouch,
    Bow,
    Present,
    Sit,
}
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Head {
    Left,
    Front,
    Right,
}
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Beat {
    pub at: f64,
    pub pose: Option<Pose>,
    pub head: Option<Head>,
}
#[derive(Clone)]
pub(super) struct Mouth {
    pub start: u64,
    pub end: u64,
    pub shape: &'static str,
}
#[derive(Clone)]
pub(super) struct Grab {
    start: u64,
    end: u64,
    angles: Vec<Point>,
}

pub(super) struct Envelope {
    pub len: u64,
    active: Vec<bool>,
}
pub(super) fn envelope(data: &[u8]) -> Result<Envelope> {
    let w = aiv_audio::parse(data)?;
    let len = w.frames() / 48;
    ensure!(
        (40..=12000).contains(&len),
        "dialogue WAV must last 40 ms to 12 seconds"
    );
    let levels: Vec<_> = (0..len)
        .step_by(40)
        .map(|i| w.rms(i * 48, (i + 40) * 48))
        .collect();
    let gate = levels.iter().copied().fold(0.01_f64, f64::max) * 0.05;
    Ok(Envelope {
        len,
        active: levels.iter().map(|v| *v >= gate).collect(),
    })
}

// ARPAbet phonemes share visible articulations. Optional vowel stress is ignored.
fn shape(p: &str) -> Result<&'static str> {
    Ok(match p.trim_end_matches(['0', '1', '2']) {
        "P" | "B" | "M" | "SIL" | "SP" => "closed",
        "F" | "V" => "bite",
        "UW" | "UH" | "W" | "OW" | "OY" | "R" => "round",
        "AA" | "AH" | "AW" | "AO" | "AE" | "AY" => "open",
        "IH" | "IY" | "EH" | "EY" | "Y" | "ER" => "wide",
        "S" | "Z" | "SH" | "ZH" | "CH" | "JH" => "teeth",
        "TH" | "DH" | "L" => "tongue",
        "T" | "D" | "N" | "K" | "G" | "NG" | "HH" => "mid",
        _ => bail!("unknown phoneme {p}, use space-separated ARPAbet"),
    })
}
fn phones(line: &Line) -> Result<Vec<&'static str>> {
    let mut out = vec![];
    if let Some(raw) = &line.phonemes {
        for p in raw.split_whitespace() {
            out.push(shape(&p.to_ascii_uppercase())?);
        }
    } else {
        let text = line.text.to_ascii_lowercase();
        let mut chars = text.chars().peekable();
        while let Some(c) = chars.next() {
            let pair = match (c, chars.peek().copied()) {
                ('s', Some('h')) => Some("SH"),
                ('c', Some('h')) => Some("CH"),
                ('t', Some('h')) => Some("TH"),
                ('p', Some('h')) => Some("F"),
                ('o', Some('o')) => Some("UW"),
                ('e', Some('e' | 'a')) => Some("IY"),
                ('o', Some('u' | 'w')) => Some("AW"),
                ('a', Some('i' | 'y')) => Some("EY"),
                _ => None,
            };
            let p = if let Some(p) = pair {
                chars.next();
                p
            } else {
                match c {
                    'प' | 'ब' | 'म' | 'প' | 'ব' | 'ম' | 'ꯄ' | 'ꯕ' | 'ꯃ' => "M",
                    'उ' | 'ऊ' | 'ु' | 'ू' | 'ओ' | 'ो' | 'ौ' | 'উ' | 'ঊ' | 'ু' | 'ূ' | 'ও' | 'ো'
                    | 'ৌ' | 'ꯨ' | 'ꯣ' => "UW",
                    'इ' | 'ई' | 'ि' | 'ी' | 'ए' | 'े' | 'ै' | 'ই' | 'ঈ' | 'ি' | 'ী' | 'এ' | 'ে'
                    | 'ৈ' | 'ꯤ' | 'ꯦ' => "IY",
                    'स' | 'श' | 'স' | 'শ' | 'ꯁ' => "S",
                    'ल' | 'ল' | 'ꯂ' => "L",
                    '।' | '॥' | '꯫' => "SIL",
                    'a' => "AE",
                    'i' => "IH",
                    'e' => "EH",
                    'o' => "OW",
                    'u' => "UW",
                    'b' | 'p' | 'm' => "M",
                    'v' | 'f' => "F",
                    's' | 'z' | 'x' => "S",
                    'w' | 'r' => "W",
                    'l' => "L",
                    'y' => "Y",
                    'c' | 'q' | 'k' => "K",
                    'j' => "JH",
                    'd' | 't' | 'g' | 'n' | 'h' => "T",
                    '.' | ',' | '!' | '?' => "SIL",
                    _ if c.is_alphanumeric() => "AH",
                    _ => continue,
                }
            };
            out.push(shape(p)?);
        }
    }
    ensure!(
        (1..=256).contains(&out.len()),
        "use 1–256 phonemes per line"
    );
    Ok(out)
}
fn articulate(
    l: &mut Layer,
    line: &Line,
    start: u64,
    len: u64,
    wav: Option<&Envelope>,
) -> Result<()> {
    let shapes = phones(line)?;
    // Distribute sounds over voiced windows only, leaving pauses closed.
    let n = len.div_ceil(40);
    let active = |i: u64| wav.is_none_or(|w| w.active[i as usize]);
    let count = (0..n).filter(|i| active(*i)).count().max(1);
    let mut j = 0;
    for i in 0..n {
        if !active(i) {
            continue;
        }
        let shape = shapes[j * shapes.len() / count];
        j += 1;
        if shape == "closed" {
            continue;
        }
        let a = start + i * 40;
        let b = start + len.min((i + 1) * 40);
        let spans = &mut l.drive.speech;
        if let Some(last) = spans.last_mut()
            && last.shape == shape
            && last.end == a
        {
            last.end = b;
        } else {
            spans.push(Mouth {
                start: a,
                end: b,
                shape,
            });
        }
    }
    // A closed-only line still replaces the expression mouth.
    if l.drive.speech.is_empty() {
        l.drive.speech.push(Mouth {
            start,
            end: start + len,
            shape: "closed",
        });
    }
    Ok(())
}
fn index(s: &Scene, id: &str) -> Result<usize> {
    s.layers
        .iter()
        .position(|l| l.id.as_deref() == Some(id))
        .with_context(|| format!("unknown scene layer {id}"))
}
fn position(l: &Layer, t: u64, middle: Point) -> Result<Point> {
    ensure!(
        l.parent.is_none() && !l.fixed && l.keys.len() <= 128,
        "use world-space root layers for tracking"
    );
    Ok(motion::sample(
        l,
        t as f64 - ms(l.start.unwrap_or(0.))? as f64,
        middle,
    ))
}
pub(super) fn prepare(
    s: &mut Scene,
    size: [u32; 2],
    mut titles: Vec<Layer>,
    mut audio: impl FnMut(&str) -> Result<Envelope>,
) -> Result<()> {
    let duration = ms(s.duration)?;
    let middle = size.map(|v| v as f64 / 2.);
    ensure!(
        s.dialogue.len() <= 32 && s.interactions.len() <= 32,
        "maximum 32 lines and 32 interactions"
    );
    let mut cursor = 0;
    let mut lines = vec![];
    let mut speakers = vec![];

    for (i, line) in s.dialogue.iter().enumerate() {
        ensure!(!line.text.trim().is_empty(), "dialogue[{i}] empty text");
        quoted(&line.text)?;
        let actor = index(s, &line.speaker)?;
        let l = &mut s.layers[actor];
        ensure!(
            l.kind == "character" && l.voice.is_none() && l.count.unwrap_or(1) == 1,
            "dialogue needs one character without layer voice"
        );
        let start = line.at.map(ms).transpose()?.unwrap_or(cursor);
        let wav = line.voice.as_deref().map(&mut audio).transpose()?;
        let len = if let Some(w) = &wav {
            ensure!(line.duration.is_none(), "voice supplies dialogue duration");
            w.len
        } else {
            line.duration
                .map(ms)
                .transpose()?
                .unwrap_or_else(|| (line.text.chars().count() as u64 * 78).clamp(800, 12000))
        };
        let end = start + len;
        let origin = ms(l.start.unwrap_or(0.))?;
        ensure!(
            start >= cursor
                && start >= origin
                && (40..=12000).contains(&len)
                && end <= duration
                && end <= ms(l.end.unwrap_or(s.duration))?,
            "dialogue[{i}] must follow the previous line and fit speaker and scene"
        );
        articulate(l, line, start - origin, len, wav.as_ref())
            .with_context(|| format!("dialogue[{i}]"))?;
        lines.push((start, end, actor));
        speakers.push((start, actor));
        if let Some(alias) = &line.voice {
            s.clips.push((alias.clone(), start, end));
        }
        if s.captions.unwrap_or(true) {
            if s.acting_group.is_some() {
                let label = format!(
                    "{}: {}",
                    l.character.as_deref().context("missing group speaker")?,
                    line.text
                );
                caption(&mut titles, "caption", i, &label, start, end);
            } else {
                caption(&mut titles, "caption", i, &line.text, start, end);
            }
        }
        cursor = end;
    }
    interactions(s, middle, duration)?;
    rig::coverage::prepare(s, size, &lines)?;
    rig::compose(s, size)?;
    if let Some(c) = &s.camera {
        if let Some(target) = &c.follow {
            let offset = c.offset.unwrap_or([0., 0.]);
            if target == "speaker" {
                ensure!(!speakers.is_empty(), "speaker camera needs dialogue");
            } else {
                speakers = vec![(0, index(s, target)?)];
            }
            let mut keys = vec![];
            let n = duration.div_ceil(50).clamp(1, 128);
            for i in 0..=n {
                let t = (i * duration + n / 2) / n;
                let j = speakers
                    .partition_point(|(start, _)| *start <= t)
                    .saturating_sub(1);
                let (at, actor) = speakers[j];
                let mut p = position(&s.layers[actor], t, middle)?;
                if j > 0 {
                    let u = ((t - at) as f64 / 400.).min(1.);
                    let prev = position(&s.layers[speakers[j - 1].1], t, middle)?;
                    for k in 0..2 {
                        p[k] = prev[k] + (p[k] - prev[k]) * u * u * (3. - 2. * u);
                    }
                }
                keys.push(Key {
                    at: t as f64 / 1000.,
                    center: Some([p[0] + offset[0], p[1] + offset[1]]),
                    ease: Some("linear".into()),
                    ..Default::default()
                });
            }
            s.camera.as_mut().unwrap().tracking = keys;
        } else {
            ensure!(c.offset.is_none(), "camera offset needs follow");
        }
    }
    // Each caption is a backing plate followed by its text. Assign overlapping
    // transcripts to separate rows, including mixed narration and dialogue.
    let mut pairs: Vec<_> = titles.chunks_exact(2).collect();
    pairs.sort_by(|a, b| a[0].start.partial_cmp(&b[0].start).unwrap());
    let mut free_at = [0.; 9];
    for pair in pairs {
        captions::place(&mut s.layers, &pair[0], &pair[1], middle, &mut free_at)?;
    }
    Ok(())
}

fn interactions(s: &mut Scene, middle: Point, duration: u64) -> Result<()> {
    let mut used = BTreeSet::new();
    for (i, cue) in s.interactions.iter().enumerate() {
        let (start, end) = (ms(cue.at)?, ms(cue.until)?);
        let actor = index(s, &cue.actor)?;
        let prop = index(s, &cue.object)?;
        let a = &s.layers[actor];
        let obj = &s.layers[prop];
        let origin = ms(a.start.unwrap_or(0.))?;
        let index = match cue.hand {
            Hand::Left => 0,
            Hand::Right => 1,
        };
        let sign = if index == 0 { -1. } else { 1. };
        ensure!(
            a.kind == "character"
                && a.count.unwrap_or(1) == 1
                && a.stride_frames.is_empty()
                && a.reach.is_none()
                && a.rotation.unwrap_or(0.) == 0.
                && a.keys
                    .iter()
                    .all(|k| k.rotation.is_none() && k.scale.is_none()),
            "interaction needs a single unrotated character with constant scale, no moves and no reach"
        );
        ensure!(
            start >= origin
                && end >= start + 40
                && end <= duration
                && end <= ms(a.end.unwrap_or(s.duration))?,
            "interactions[{i}] outside actor span"
        );
        ensure!(
            prop != actor
                && obj.kind != "character"
                && obj.count.unwrap_or(1) == 1
                && obj.start.is_none()
                && obj.end.is_none()
                && obj.parent.is_none()
                && !obj.fixed
                && (used.contains(&prop) || obj.keys.is_empty()),
            "interaction object must be a static scene root"
        );
        let last = obj.keys.last();
        ensure!(
            last.is_none_or(|k| k.at * 1000. <= start as f64 + 0.001),
            "object interactions must be in order"
        );
        let p = last.and_then(|k| k.center).or(obj.center).unwrap_or(middle);
        let scale = a.scale.unwrap_or(1.);
        scalar(2, scale)?;
        let first = position(a, start, middle)?;
        let finish = position(a, end, middle)?;
        let dest = cue
            .to
            .unwrap_or([p[0] + finish[0] - first[0], p[1] + finish[1] - first[1]]);
        let mut keys = vec![];
        let mut angles: Vec<Point> = vec![];
        let shared = s
            .interactions
            .iter()
            .filter(|c| c.object == cue.object || (c.actor == cue.actor && c.hand == cue.hand))
            .count() as u64;
        let n = (end - start).div_ceil(40).min(48.min(126 / shared - 2));
        for k in 0..=n {
            let t = start + ((end - start) * k + n / 2) / n;
            let u = (t - start) as f64 / (end - start) as f64;
            let f = u * u * (3. - 2. * u);
            let chest = position(a, t, middle)?;
            let point = std::array::from_fn(|j| {
                chest[j] + (p[j] - first[j]) * (1. - f) + (dest[j] - finish[j]) * f
            });
            let delta = [
                (point[0] - chest[0]) / scale - sign * 62.,
                (point[1] - chest[1]) / scale + 26.,
            ];
            ensure!(
                (15.999..=136.001).contains(&delta[0].hypot(delta[1])),
                "interactions[{i}] object beyond arm range, place it 16–136 px from the shoulder"
            );
            let mut angle = motion::solve(delta, sign);
            if let Some(prev) = angles.last() {
                angle[0] += 360. * ((prev[0] - angle[0]) / 360.).round();
            }
            angles.push(angle);
            if t > 0 && (k != 0 || last.is_none_or(|v| v.at * 1000. + 0.001 < t as f64)) {
                keys.push(Key {
                    at: t as f64 / 1000.,
                    center: Some(point),
                    ease: Some("linear".into()),
                    ..Default::default()
                });
            }
        }
        let grabs = &mut s.layers[actor].drive.grabs[index];
        ensure!(
            grabs.last().is_none_or(|g| g.end + 40 <= start - origin),
            "leave at least 40 ms between grabs by one hand"
        );
        grabs.push(Grab {
            start: start - origin,
            end: end - origin,
            angles,
        });
        used.insert(prop);
        s.layers[prop].keys.extend(keys);
    }
    Ok(())
}

// [upper arm, forearm, leg, torso tilt, head tilt, vertical shift]
fn joints(p: Pose, side: usize) -> [f64; 6] {
    match p {
        Pose::LeanLeft | Pose::LeanRight => {
            let left = matches!(p, Pose::LeanLeft);
            let tilt = if left { -1. } else { 1. };
            let (upper, lower) = if (side == 0) == left {
                (-96., -28.)
            } else {
                (-34., 94.)
            };
            [upper, lower, -17., tilt * 11., tilt * 16., 5.]
        }
        Pose::Shrug => [-51., -88., -6., 0., -12., 1.],
        Pose::Stretch => [-156., -14., -5., 0., 4., 0.],
        Pose::Stand => [-20., 12., 0., 0., 0., 0.],
        Pose::Cheer => [-125., -35., -16., 0., -5., -8.],
        Pose::Crouch => [-57., 45., -55., 0., 7., 26.],
        Pose::Bow => [-10., 20., -9., 14., 21., 17.],
        Pose::Present => [-32., -65., -12., -6., -7., 0.],
        Pose::Sit => [-15., -32., -78., 0., 3., 39.],
    }
}
fn yaw(head: Head) -> f64 {
    match head {
        Head::Left => -1.,
        Head::Front => 0.,
        Head::Right => 1.,
    }
}
pub(super) fn direct(l: &Layer, parts: &mut Vec<Layer>, duration: u64) -> Result<()> {
    ensure!(l.beats.len() <= 64, "maximum 64 beats");
    let mut poses = vec![];
    let mut heads = vec![];
    let mut prev = 0;
    for b in &l.beats {
        let at = ms(b.at)?;
        ensure!(
            at > prev && at <= duration && (b.pose.is_some() || b.head.is_some()),
            "beats need increasing times and pose or head"
        );
        if let Some(p) = b.pose {
            poses.push((at, p));
        }
        if let Some(h) = b.head {
            heads.push((at, yaw(h)));
        }
        prev = at;
    }
    let posing = l.pose.is_some() || !poses.is_empty();
    let turning = l.head.is_some() || !heads.is_empty();
    ensure!(
        !posing || l.action.as_deref().is_none_or(|v| v == "idle"),
        "pose replaces character action"
    );
    if turning {
        // Move the head on its own joint, leaving the nod and pose tracks intact.
        let y = yaw(l.head.unwrap_or(Head::Front));
        let mut neck = Layer {
            id: Some("neck".into()),
            kind: "group".into(),
            center: Some([6. * y, 0.]),
            rotation: Some(2. * y),
            ..Default::default()
        };
        for &(t, y) in &heads {
            neck.keys.push(Key {
                center: Some([6. * y, 0.]),
                ..rotation(t, 2. * y)
            });
        }
        parts.push(neck);
    }
    for part in parts {
        if turning && part.id.as_deref() == Some("head") {
            part.parent = Some("neck".into());
        }
        let id = part.id.clone().unwrap();
        let (side, sign, slot) = if let Some(k) = id.strip_prefix("left") {
            (0, -1., k)
        } else {
            (1, 1., id.strip_prefix("right").unwrap_or(&id))
        };
        let arm = matches!(slot, "Arm" | "Forearm");
        if arm && !l.drive.grabs[side].is_empty() {
            let j = usize::from(slot == "Forearm");
            let rest = sign * [-20., 12.][j];
            part.rotation = Some(rest);
            part.keys.clear();
            let mut last = 0;
            for grab in &l.drive.grabs[side] {
                let lead = grab.start.saturating_sub(250);
                if lead > last {
                    part.keys.push(rotation(lead, rest));
                }
                let n = grab.angles.len() - 1;
                for (k, a) in grab.angles.iter().enumerate() {
                    let t =
                        grab.start + ((grab.end - grab.start) * k as u64 + n as u64 / 2) / n as u64;
                    if t == 0 {
                        part.rotation = Some(a[j]);
                    } else {
                        let mut key = rotation(t, a[j]);
                        if k > 0 {
                            key.ease = Some("linear".into());
                        }
                        part.keys.push(key);
                    }
                }
                last = grab.end;
            }
            if last < duration {
                part.keys.push(rotation((last + 250).min(duration), rest));
            }
            continue;
        }
        if slot == "face" && turning {
            part.center = Some([16. * yaw(l.head.unwrap_or(Head::Front)), -64.]);
            for &(t, y) in &heads {
                part.keys.push(Key {
                    at: t as f64 / 1000.,
                    center: Some([16. * y, -64.]),
                    ..Default::default()
                });
            }
        }
        if !posing || (arm && !l.drive.arms[side].is_empty()) {
            continue;
        }
        let original = part.center.unwrap();
        let value = |a: [f64; 6]| -> Option<(f64, Point)> {
            let [x, y] = original;
            Some(match slot {
                "Arm" => (sign * a[0], [x, y + a[5]]),
                "Forearm" => (sign * a[1], original),
                "Leg" => (sign * a[2], [x, y + a[5]]),
                "Foot" => (-sign * a[2], original),
                "body" => (a[3], [x, y + a[5]]),
                "head" => (a[4], [x - a[3] * 0.45, y + a[5]]),
                _ => return None,
            })
        };
        if let Some((angle, p)) = value(joints(l.pose.unwrap_or(Pose::Stand), side)) {
            part.rotation = Some(angle);
            part.center = Some(p);
            part.keys.clear();
            for &(t, pose) in &poses {
                let (a, center) = value(joints(pose, side)).unwrap();
                part.keys.push(Key {
                    center: Some(center),
                    ..rotation(t, a)
                });
            }
        }
    }
    Ok(())
}
fn rotation(t: u64, a: f64) -> Key {
    Key {
        at: t as f64 / 1000.,
        rotation: Some(a),
        ..Default::default()
    }
}

mod captions;
pub(super) fn caption(
    titles: &mut Vec<Layer>,
    prefix: &str,
    i: usize,
    text: &str,
    start: u64,
    end: u64,
) {
    let base = Layer {
        fixed: true,
        depth: i32::MAX,
        start: Some(start as f64 / 1000.),
        end: Some(end as f64 / 1000.),

        ..Default::default()
    };
    titles.push(Layer {
        id: Some(format!("{prefix}Plate{}", i + 1)),
        kind: "pill".into(),
        color: Some("#10182C".into()),
        opacity: Some(0.9),

        ..base.clone()
    });
    titles.push(Layer {
        id: Some(format!("{prefix}{}", i + 1)),
        kind: "text".into(),
        text: Some(text.to_owned()),

        ..base
    });
}
