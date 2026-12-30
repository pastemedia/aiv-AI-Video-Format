//! Opt-in direction. All timing is local to the recorded or estimated line.
use super::*;
use direction::Pose;

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Style {
    Drama,
    Comedy,
    Intimate,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Emotion {
    Calm,
    Joy,
    Fear,
    Anger,
    Sorrow,
    Wonder,
    Surprise,
}

impl Speech {
    pub(super) fn performance(
        &self,
        style: Option<Style>,
        paired: bool,
    ) -> Option<(Style, Emotion, Option<Emotion>)> {
        if self.shot != Shot::Shift
            && style.is_none()
            && self.emotion.is_none()
            && self.reaction.is_none()
        {
            return None;
        }
        let style = style.unwrap_or(Style::Drama);
        let mood = self.emotion.unwrap_or_else(|| {
            let text = self.text.trim_end();
            if text.ends_with('?') {
                Emotion::Wonder
            } else if text.ends_with("...") || text.ends_with('…') {
                Emotion::Sorrow
            } else if text.ends_with('!') {
                match style {
                    Style::Drama => Emotion::Surprise,
                    _ => Emotion::Joy,
                }
            } else {
                Emotion::Calm
            }
        });
        let response = paired.then(|| {
            self.reaction.unwrap_or(match mood {
                Emotion::Joy => Emotion::Joy,
                Emotion::Sorrow | Emotion::Fear => Emotion::Sorrow,
                Emotion::Anger => Emotion::Surprise,
                Emotion::Surprise if matches!(style, Style::Comedy) => Emotion::Joy,
                _ => Emotion::Wonder,
            })
        });
        Some((style, mood, response))
    }
}
impl Style {
    pub(super) fn shot(self, index: usize, paired: bool, mood: Emotion) -> Shot {
        if index == 0 {
            return Shot::Wide;
        }
        if !paired {
            return Shot::Close;
        }
        match self {
            Self::Drama => match mood {
                Emotion::Fear | Emotion::Sorrow => Shot::Close,
                Emotion::Surprise | Emotion::Wonder => Shot::Shift,
                _ => Shot::Reverse,
            },
            Self::Comedy if matches!(mood, Emotion::Joy | Emotion::Surprise) => Shot::Shift,
            Self::Comedy => Shot::Pair,
            Self::Intimate if matches!(mood, Emotion::Wonder | Emotion::Sorrow) => Shot::Shift,
            Self::Intimate => Shot::Close,
        }
    }
}
impl Emotion {
    pub(super) fn play(
        self,
        layer: &mut Layer,
        duration: f64,
        listening: bool,
        face: Option<&str>,
    ) {
        let (name, pose) = match self {
            Self::Calm => ("neutral", Pose::Present),
            Self::Joy => ("laugh", Pose::Cheer),
            Self::Fear => ("surprised", Pose::Crouch),
            Self::Anger => ("angry", Pose::Present),
            Self::Sorrow => ("sad", Pose::Bow),
            Self::Wonder => ("curious", Pose::Shrug),
            Self::Surprise => ("surprised", Pose::Shrug),
        };
        let name = face.unwrap_or(name);
        if listening {
            layer.expression.get_or_insert_with(|| "neutral".into());
            layer.expressions.push(rig::Expression {
                at: duration * 0.49,
                name: name.into(),
            });
        } else {
            layer.expression = Some(name.into());
        }
        let start = if listening { 0.42 } else { 0.08 };
        for (t, p) in [
            (start, Pose::Stand),
            (start + 0.24, pose),
            (0.96, Pose::Stand),
        ] {
            layer.beats.push(direction::Beat {
                at: duration * t,
                pose: Some(p),
                head: None,
            });
        }
    }
}
