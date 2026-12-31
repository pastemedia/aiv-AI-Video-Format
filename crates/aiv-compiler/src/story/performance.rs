//! A silent exchange uses two existing human rigs and a shared scene clock.
use super::*;
use acting::Gesture;
use direction::{Beat, Head, Pose};

pub(super) const RESPONSE: u64 = 650;
pub(super) const VERBS: [&str; 6] = [
    "asks",
    "answers",
    "reassures",
    "thanks",
    "surprises",
    "congratulates",
];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Cue {
    pub actor: String,
    pub partner: String,
    pub at: f64,
    action: String,
}

struct Role(&'static str, Pose, Gesture, &'static str);

fn roles(action: &str) -> Result<[Role; 2]> {
    use Gesture::*;
    use Pose::*;
    Ok(match action {
        "asks" => [
            Role("curious", Shrug, Open, "curious"),
            Role("surprised", Present, Open, "neutral"),
        ],
        "answers" => [
            Role("neutral", Present, Point, "happy"),
            Role("curious", Bow, Relaxed, "happy"),
        ],
        "reassures" => [
            Role("happy", Present, Open, "happy"),
            Role("sad", Bow, Relaxed, "happy"),
        ],
        "thanks" => [
            Role("happy", Bow, Open, "happy"),
            Role("happy", Present, Thumbs, "wink"),
        ],
        "surprises" => [
            Role("wink", Stretch, Peace, "happy"),
            Role("surprised", Shrug, Open, "laugh"),
        ],
        "congratulates" => [
            Role("laugh", Cheer, Thumbs, "happy"),
            Role("surprised", Cheer, Open, "happy"),
        ],
        _ => bail!("unknown performance {action}"),
    })
}

fn animate(l: &mut Layer, start: u64, role: Role) {
    let Role(mood, pose, gesture, end) = role;
    let seconds = |t: u64| t as f64 / 1000.;
    // Hold the rest pose through any pause before the next gesture.
    for (offset, p) in [
        (0, Pose::Stand),
        (230, pose),
        (390, pose),
        (680, Pose::Stand),
    ] {
        let t = start + offset;
        if t == 0 {
            l.pose = Some(p);
        } else {
            l.beats.push(Beat {
                at: seconds(t),
                pose: Some(p),
                head: None,
            });
        }
    }
    for (t, face) in [(start, mood), (start + 440, end)] {
        if t == 0 {
            l.expression = Some(face.into());
        } else {
            l.expressions.push(rig::Expression {
                at: seconds(t),
                name: face.into(),
            });
        }
    }
    l.hand_cues.push((start + 110, gesture));
    l.hand_cues.push((start + 590, Gesture::Relaxed));
}

pub(super) fn prepare(scene: &mut Scene) -> Result<()> {
    let Some(first) = scene.performances.first() else {
        return Ok(());
    };
    ensure!(
        scene.performances.len() <= 16,
        "maximum 16 performance cues per scene"
    );
    let duration = ms(scene.duration)?;
    let find = |name: &str| -> Result<usize> {
        let mut actors = scene
            .layers
            .iter()
            .enumerate()
            .filter(|(_, l)| l.kind == "character" && l.character.as_deref() == Some(name));
        let (i, l) = actors
            .next()
            .with_context(|| format!("missing performer {name}"))?;
        ensure!(
            actors.next().is_none()
                && l.id.is_some()
                && l.center.is_some()
                && l.start.is_none()
                && l.end.is_none()
                && l.parent.is_none()
                && l.action.is_none()
                && l.beats.is_empty()
                && l.pose.is_none()
                && l.expressions.is_empty()
                && l.hand_cues.is_empty()
                && l.look_at.is_none()
                && l.reach.is_none()
                && l.walk_path.is_none()
                && l.moves.is_none()
                && l.keys.is_empty()
                && l.count.unwrap_or(1) == 1,
            "{name} needs one stationary full-scene character with free acting tracks"
        );
        Ok(i)
    };
    let a = find(&first.actor)?;
    let b = find(&first.partner)?;
    ensure!(a != b, "actor and partner must differ");
    for (i, j) in [(a, b), (b, a)] {
        let target = &scene.layers[j];
        let id = target.id.clone().unwrap();
        let x = target.center.unwrap()[0];
        let actor = &mut scene.layers[i];
        let dx = x - actor.center.unwrap()[0];
        ensure!(dx != 0., "separate performers horizontally");
        actor.look_at = Some(motion::Target::Eyes(id));
        actor.head = Some(if dx > 0. { Head::Right } else { Head::Left });
    }
    let mut next = 0;
    for cue in &scene.performances {
        let at = ms(cue.at)?;
        ensure!(
            at >= next && at + 1400 <= duration,
            "allow 1.4s for each performance in time order"
        );
        let (i, j) = if cue.actor == first.actor && cue.partner == first.partner {
            (a, b)
        } else if cue.actor == first.partner && cue.partner == first.actor {
            (b, a)
        } else {
            bail!("use the same two performers within a scene")
        };
        let [lead, response] = roles(&cue.action)?;
        animate(&mut scene.layers[i], at, lead);
        animate(&mut scene.layers[j], at + RESPONSE, response);
        next = at + 1400;
    }
    Ok(())
}
