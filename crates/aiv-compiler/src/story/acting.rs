//! Reusable acting directions use fractions of each actor's visible interval.
use super::*;
use direction::{Head, Pose};
#[derive(Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Gesture {
    #[default]
    Relaxed,
    Open,
    Fist,
    Point,
    Peace,
    Thumbs,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Routine {
    id: String,
    steps: Vec<Step>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Step {
    at: f64,
    pose: Option<Pose>,
    head: Option<Head>,
    expression: Option<String>,
    gesture: Option<Gesture>,
}
fn builtin(id: &str) -> Option<Vec<Step>> {
    use Head::*;
    use Pose::*;
    let sequence = match id {
        "proud" => [
            (0., Bow, Left, "neutral"),
            (0.36, Stand, Front, "happy"),
            (0.68, Present, Right, "wink"),
            (0.84, Stand, Front, "happy"),
        ],
        "shy" => [
            (0., Stand, Right, "neutral"),
            (0.32, Bow, Left, "blink"),
            (0.46, Bow, Left, "happy"),
            (0.82, Stand, Front, "happy"),
        ],
        "excited" => [
            (0., Stand, Front, "surprised"),
            (0.23, Crouch, Front, "happy"),
            (0.47, Cheer, Front, "happy"),
            (0.9, Stand, Front, "happy"),
        ],
        "worried" => [
            (0., Stand, Left, "sad"),
            (0.28, Bow, Right, "surprised"),
            (0.62, Stand, Left, "sad"),
            (0.86, Stand, Front, "neutral"),
        ],
        _ => return None,
    };
    Some(
        sequence
            .into_iter()
            .map(|(at, p, h, e)| Step {
                at,
                pose: Some(p),
                head: Some(h),
                expression: Some(e.into()),
                gesture: None,
            })
            .collect(),
    )
}
pub(super) fn prepare(story: &mut Story) -> Result<()> {
    let mut ids = BTreeSet::new();
    ensure!(story.routines.len() <= 64, "maximum 64 routines");
    for r in &story.routines {
        ensure!(
            ids.insert(name(Some(&r.id), "", 0)?) && builtin(&r.id).is_none(),
            "duplicate or reserved routine {}",
            r.id
        );
        ensure!(
            (1..=64).contains(&r.steps.len()) && r.steps.windows(2).all(|w| w[0].at < w[1].at),
            "use 1–64 ordered routine steps"
        );
        for k in &r.steps {
            ensure!(
                (0.0..1.).contains(&k.at)
                    && (k.pose.is_some()
                        || k.expression.is_some()
                        || k.head.is_some()
                        || k.gesture.is_some()),
                "routine steps need a cue at 0 <= at < 1"
            );
            if let Some(e) = &k.expression {
                ensure!(
                    matches!(
                        e.as_str(),
                        "neutral"
                            | "happy"
                            | "blink"
                            | "surprised"
                            | "sad"
                            | "talk"
                            | "angry"
                            | "wink"
                    ),
                    "unknown routine expression {e}"
                );
            }
        }
    }
    for s in &mut story.scenes {
        for l in &mut s.layers {
            let Some(id) = l.routine.take() else { continue };
            ensure!(
                l.kind == "character"
                    && l.count.unwrap_or(1) == 1
                    && l.beats.is_empty()
                    && l.expressions.is_empty(),
                "use routine on a single character without beats or expressions"
            );
            let built = builtin(&id);
            let steps = built
                .as_ref()
                .or_else(|| story.routines.iter().find(|r| r.id == id).map(|r| &r.steps))
                .with_context(|| format!("unknown routine {id}"))?;
            let len = ms(l.end.unwrap_or(s.duration))?.saturating_sub(ms(l.start.unwrap_or(0.))?);
            let mut last = None;
            for k in steps {
                let t = (k.at * len as f64).round() as u64;
                ensure!(
                    t < len && last.is_none_or(|prev| prev < t) && (t > 0 || k.at == 0.),
                    "routine {id} needs a longer span"
                );
                last = Some(t);
                if t == 0 {
                    l.pose = k.pose.or(l.pose);
                    l.head = k.head.or(l.head);
                    l.gesture = k.gesture.or(l.gesture);
                    if let Some(e) = &k.expression {
                        l.expression = Some(e.clone())
                    }
                } else {
                    let at = t as f64 / 1000.;
                    if k.pose.is_some() || k.head.is_some() {
                        l.beats.push(direction::Beat {
                            at,
                            pose: k.pose,
                            head: k.head,
                        });
                    }
                    if let Some(e) = &k.expression {
                        l.expressions.push(rig::Expression {
                            at,
                            name: e.clone(),
                        });
                    }
                    if let Some(g) = k.gesture {
                        l.hand_cues.push((t, g));
                    }
                }
            }
        }
    }
    Ok(())
}
