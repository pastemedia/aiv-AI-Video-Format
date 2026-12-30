//! Stage a small cast with equal-length phrases and optional canon timing.
use super::*;
use direction::{Beat, Head, Pose};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Plan {
    cast: Vec<String>,
    moves: Vec<Move>,
    #[serde(default)]
    stagger: f64,
    camera: Option<Shot>,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Shot {
    Push,
    Sweep,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Move {
    Sway,
    Stretch,
    Shrug,
    Celebrate,
    Bow,
}

impl Move {
    fn cues(&self) -> [(Pose, Head, &'static str); 3] {
        use Head::*;
        use Pose::*;
        match self {
            Self::Sway => [
                (LeanLeft, Left, "happy"),
                (LeanRight, Right, "happy"),
                (Stand, Front, "happy"),
            ],
            Self::Stretch => [
                (Crouch, Front, "blink"),
                (Stretch, Front, "surprised"),
                (Stand, Front, "happy"),
            ],
            Self::Shrug => [
                (Stand, Left, "neutral"),
                (Shrug, Right, "surprised"),
                (Stand, Front, "wink"),
            ],
            Self::Celebrate => [
                (Crouch, Front, "happy"),
                (Cheer, Front, "happy"),
                (Stand, Front, "happy"),
            ],
            Self::Bow => [
                (Present, Front, "happy"),
                (Bow, Front, "blink"),
                (Stand, Front, "happy"),
            ],
        }
    }
}
pub(super) fn prepare(story: &mut Story, size: [u32; 2]) -> Result<()> {
    let [w, h] = size.map(f64::from);
    let mut total = 0;
    for (index, s) in story.scenes.iter_mut().enumerate() {
        let Some(plan) = s.choreography.take() else {
            continue;
        };
        let n = plan.cast.len();
        total += n;
        ensure!(total <= 256, "maximum 256 scene characters for motion cues");
        let count = plan.moves.len() as u64;
        ensure!(
            (1..=6).contains(&n) && (1..=16).contains(&count),
            "scenes[{index}] choreography needs 1–6 actors and 1–16 moves"
        );
        let step = ms(plan.stagger)?;
        let duration = ms(s.duration)?;
        let delay = step * (n as u64 - 1);
        ensure!(
            duration >= delay + 400 * count,
            "scenes[{index}] allow 0.4s per move plus cast stagger"
        );
        if let Some(shot) = plan.camera {
            ensure!(
                s.camera.is_none(),
                "choose either choreography camera or scene camera"
            );
            s.camera = Some(match shot {
                Shot::Push => rig::Camera::shot([w / 2., h / 2.], 1., Some(s.duration)),
                Shot::Sweep => rig::Camera::sweep([w, h], s.duration),
            });
        }
        let spacing = w * 0.82 / n as f64;
        let scale = (spacing / 400.).min(h / 550.);
        let y = h * 0.80 - 196. * scale;
        let mut seen = BTreeSet::new();
        for (i, id) in plan.cast.iter().enumerate() {
            name(Some(id), "", 0)?;
            ensure!(seen.insert(id), "duplicate choreography actor {id}");
            if !story.characters.iter().any(|c| c.id == *id) {
                ensure!(
                    story.characters.len() < 128,
                    "maximum 128 character definitions"
                );
                story
                    .characters
                    .push(motion::Character::performer(id.clone(), i));
            }
            let x = w / 2. + (i as f64 - (n - 1) as f64 / 2.) * spacing;
            s.layers.push(Layer {
                kind: "ellipse".into(),
                center: Some([x, 0.80 * h]),
                size: Some([210. * scale, 24. * scale]),
                color: Some("#15132B".into()),
                opacity: Some(0.29),
                ..Default::default()
            });
            let mut actor = Layer {
                kind: "character".into(),
                character: Some(id.clone()),
                id: Some(id.clone()),
                center: Some([x, y]),
                scale: Some(scale),
                pose: Some(Pose::Stand),
                head: Some(Head::Front),
                expression: Some("happy".into()),
                natural: true,
                ..Default::default()
            };
            let offset = i as u64 * step;
            if offset > 0 {
                actor.beats.push(Beat {
                    at: offset as f64 / 1000.,
                    pose: actor.pose,
                    head: actor.head,
                });
            }
            // Use absolute integer times so rounding cannot accumulate over moves.
            for (j, movement) in plan.moves.iter().enumerate() {
                for (fraction, (pose, head, face)) in [25, 58, 94].into_iter().zip(movement.cues())
                {
                    let t =
                        offset + (duration - delay) * (100 * j as u64 + fraction) / (100 * count);
                    let at = t as f64 / 1000.;
                    actor.beats.push(Beat {
                        at,
                        pose: Some(pose),
                        head: Some(head),
                    });
                    actor.expressions.push(rig::Expression {
                        at,
                        name: face.into(),
                    });
                }
            }
            s.layers.push(actor);
        }
    }
    Ok(())
}
