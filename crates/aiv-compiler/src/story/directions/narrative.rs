//! Controlled English. A location owns the blocking until the next location.
use super::*;

struct Location<'a> {
    place: &'static str,
    time: &'static str,
    cast: Vec<&'a str>,
    beats: Vec<Vec<Cue<'a>>>,
}
struct Cue<'a> {
    actor: &'a str,
    verb: &'static str,
    speech: Option<&'a str>,
}

// Only punctuation outside dialogue can end a shot.
fn sentences(text: &str) -> Result<Vec<&str>> {
    let mut out = Vec::new();
    let mut quoted = false;
    let mut start = 0;
    for (i, c) in text.char_indices() {
        if c == '"' {
            quoted = !quoted;
            if !quoted {
                out.push(text[start..=i].trim());
                start = i + 1;
            }
        }
        if !quoted && matches!(c, '.' | '!' | '?' | '\n') {
            let sentence = text[start..i].trim();
            if !sentence.is_empty() {
                out.push(sentence);
            }
            start = i + 1;
        }
        ensure!(out.len() <= 100, "maximum 100 shots");
    }
    ensure!(!quoted, "unclosed dialogue quote");
    if !text[start..].trim().is_empty() {
        out.push(text[start..].trim());
    }
    ensure!(out.len() <= 100, "maximum 100 shots");
    Ok(out)
}

fn parse<'a>(text: &'a str, reader: &mut Reader) -> Result<Vec<Location<'a>>> {
    let mut locations = Vec::new();
    for (i, sentence) in sentences(text)?.into_iter().enumerate() {
        let at = format!("sentence {}", i + 1);
        reader.at = at.clone();
        ensure!(sentence.len() <= 512, "{at}: maximum 512 bytes");
        let first = sentence.split_whitespace().next().unwrap();
        let body = if first.eq_ignore_ascii_case("in") {
            let (prefix, body) = sentence[first.len()..]
                .split_once(',')
                .with_context(|| format!("{at}: try In the city at night, Mira waves."))?;
            let words: Vec<_> = prefix.split_whitespace().collect();
            let words = match words.as_slice() {
                [the, rest @ ..] if the.eq_ignore_ascii_case("the") => rest,
                rest => rest,
            };
            let setting = reader.header(words).context(at.clone())?;
            ensure!(
                setting.duration.is_none(),
                "{at}: story shots are timed automatically"
            );
            locations.push(Location {
                place: setting.place,
                time: setting.time,
                cast: vec![],
                beats: vec![],
            });
            body.trim()
        } else if first.trim_end_matches(',').eq_ignore_ascii_case("then") {
            sentence[first.len()..].trim()
        } else {
            sentence
        };
        let loc = locations
            .last_mut()
            .with_context(|| format!("{at}: begin with In the forest, Mira waves."))?;
        let mut cues = Vec::new();
        let (actions, speech) = if let Some((actions, line)) = body.split_once('"') {
            let line = line
                .strip_suffix('"')
                .with_context(|| format!("{at}: close the dialogue at the end of the sentence"))?;
            ensure!(
                !line.contains(['"', '\n', '\r'])
                    && !line.trim().is_empty()
                    && line.chars().count() <= 80,
                "{at}: use one quoted line of 1–80 characters"
            );
            (actions, Some(line))
        } else {
            (body, None)
        };
        for clause in actions.split(" and ") {
            let words: Vec<_> = clause.split_whitespace().collect();
            let [actor, verb, rest @ ..] = words.as_slice() else {
                bail!("{at}: expected a name and action")
            };
            let group = actor.eq_ignore_ascii_case("they") || actor.eq_ignore_ascii_case("both");
            const VERBS: &[&str] = &[
                "says", "waves", "waits", "nods", "bows", "cheers", "walks", "shrugs", "smiles",
                "gasps", "frowns",
            ];
            let verb = if group {
                VERBS
                    .iter()
                    .copied()
                    .find(|v| v.trim_end_matches('s').eq_ignore_ascii_case(verb))
                    .with_context(|| format!("{at}: try They cheer or Both wave"))?
            } else {
                reader.word(verb, VERBS).context(at.clone())?
            };
            let verb = match (verb, rest) {
                ("walks", [side]) => reader.word(side, &["left", "right"]).context(at.clone())?,
                ("walks", _) => bail!("{at}: use walks left or walks right"),
                (_, []) => verb,
                _ => bail!("{at}: use a single action per actor"),
            };
            ensure!(
                (verb == "says") == speech.is_some(),
                "{at}: use Mira says \"Hello\" in its own sentence"
            );

            let names = if group {
                ensure!(
                    loc.cast.len() >= 2
                        && (!actor.eq_ignore_ascii_case("both") || loc.cast.len() == 2)
                        && speech.is_none(),
                    "{at}: group requires established actors and a non-speaking action"
                );
                loc.cast.clone()
            } else {
                name(Some(actor), "", 0).context(at.clone())?;
                vec![*actor]
            };
            for actor in names {
                if !loc.cast.contains(&actor) {
                    ensure!(loc.cast.len() < 4, "{at}: at most four actors per location");
                    loc.cast.push(actor);
                }
                ensure!(
                    !cues.iter().any(|c: &Cue| c.actor == actor),
                    "{at}: duplicate actor {actor}"
                );
                cues.push(Cue {
                    actor,
                    verb,
                    speech,
                });
            }
        }
        ensure!(
            speech.is_none() || cues.len() == 1,
            "{at}: one speaker per shot"
        );
        loc.beats.push(cues);
    }
    Ok(locations)
}

pub(super) fn expand(
    text: &str,
    [w, h]: [f64; 2],
    reader: &mut Reader,
    cast: &mut Vec<Value>,
    envs: &mut Vec<Value>,
    notes: &mut Vec<String>,
) -> Result<Vec<Value>> {
    let mut scenes = vec![];
    for location in parse(text, reader)? {
        let lane = w * 0.88 / location.cast.len() as f64;
        let scale = (h / 810.).min(lane / 490.);
        let y = h * 0.615;
        let mut active = 0;
        let mut positions: Vec<_> = (0..location.cast.len())
            .map(|i| w * 0.06 + lane * (i as f64 + 0.5))
            .collect();
        for (cut, cues) in location.beats.into_iter().enumerate() {
            let slot = |id: &str| location.cast.iter().position(|a| *a == id).unwrap();
            let lead = &cues[0];
            let focus = slot(lead.actor);
            active = active.max(1 + cues.iter().map(|c| slot(c.actor)).max().unwrap());
            let walking = cues.iter().any(|c| matches!(c.verb, "left" | "right"));
            let group = cues.len() > 1;
            let reaction = matches!(lead.verb, "gasps" | "frowns" | "smiles" | "shrugs" | "nods");
            let framing = if cut == 0 {
                "wide"
            } else if walking && !group {
                "tracking"
            } else if group {
                "ensemble"
            } else if lead.speech.is_some() {
                "dialogue"
            } else if reaction {
                "reaction"
            } else {
                "medium"
            };
            let duration = if let Some(line) = lead.speech {
                (line.chars().count() as f64 * 0.078).max(1.2) + 0.5
            } else if walking {
                2.6
            } else if cut == 0 {
                2.2
            } else if reaction {
                1.4
            } else {
                1.9
            };
            let mut scene = Shot {
                place: location.place,
                time: location.time,
                duration: Some(duration),
                ..Default::default()
            }
            .emit(scenes.len() + 1, [w, h], cast, envs);
            let mut layers = Vec::new();
            if cut > 0 {
                let obj = scene.as_object_mut().unwrap();
                obj.remove("transition");
                obj.remove("transitionDuration");
            }
            let start = positions[focus];
            for (i, x) in positions[..active].iter_mut().enumerate() {
                let verb = cues
                    .iter()
                    .find(|c| c.actor == location.cast[i])
                    .map_or("waits", |c| c.verb);
                let mut shadow = json!({"kind":"ellipse","center":[*x,y+196.*scale],"size":[scale*215.,scale*24.],"color":"#141027","opacity":0.33});
                let id = location.cast[i];
                ensure_actor(cast, id);
                let mut actor = json!({"id":format!("subject{i}"),"kind":"character","character":id,"scale":scale,"natural":true});
                actor["center"] = json!([*x, y]);
                actor["expression"] = json!(match verb {
                    "gasps" => "surprised",
                    "frowns" => "sad",
                    "waits" | "says" => "neutral",
                    _ => "happy",
                });
                if !group && active > 1 {
                    let target = if i == focus {
                        if i == 0 { 1 } else { i - 1 }
                    } else {
                        focus
                    };
                    actor["head"] = json!(if i < target { "right" } else { "left" });
                    actor["lookAt"] = json!(format!("subject{target}"));
                }
                match verb {
                    "left" | "right" => {
                        let dx = if verb == "left" { -1. } else { 1. };
                        let end = w * 0.06 + lane * (i as f64 + 0.5 + dx * 0.18);
                        if cut == 0 {
                            *x -= dx * lane * 0.18;
                        }
                        ensure!(
                            (*x - end).abs() > 0.001,
                            "shot {}: {} already at the {} edge of their lane",
                            scenes.len() + 1,
                            location.cast[i],
                            verb
                        );
                        actor.as_object_mut().unwrap().remove("center");
                        actor["walkPath"] = json!([[*x, y], [end, y]]);
                        actor["head"] = json!(verb);
                        actor.as_object_mut().unwrap().remove("lookAt");
                        shadow["center"] = json!([*x, y + 196. * scale]);
                        shadow["keys"] =
                            json!([{"at":duration,"center":[end,y+196.*scale],"ease":"linear"}]);
                        *x = end;
                    }
                    "nods" | "waves" => actor["action"] = json!(verb.trim_end_matches('s')),
                    "shrugs" | "bows" | "cheers" => {
                        actor["pose"] = json!(verb.trim_end_matches('s'))
                    }
                    _ => {}
                }
                layers.extend([shadow, actor]);
            }
            scene["layers"] = json!(layers);
            if let Some(line) = lead.speech {
                scene["dialogue"] = json!([{"speaker":format!("subject{focus}"),"text":line,"at":0.2,"duration":duration-0.5}]);
            }
            let zoom = match framing {
                "dialogue" | "reaction" => (h / (335. * scale)).clamp(1.45, 4.),
                "medium" => 1.3,
                "tracking" if !group => 1.2,
                _ => 1.,
            };
            if zoom > 1. {
                let clamp = |v: f64, extent: f64| {
                    v.clamp(extent / (2. * zoom), extent - extent / (2. * zoom))
                };
                let cy = clamp(
                    if matches!(framing, "dialogue" | "reaction") {
                        y - 72. * scale
                    } else {
                        y
                    },
                    h,
                );
                // Map the whole stage onto the legal pan range. Clamping both
                // endpoints independently would freeze walks near either edge.
                let pan = |x: f64| {
                    if framing == "tracking" {
                        w / (2. * zoom) + x * (1. - 1. / zoom)
                    } else {
                        clamp(x, w)
                    }
                };
                scene["camera"] = json!({"center":[pan(start),cy],"zoom":zoom,"keys":[{"at":duration,"center":[pan(positions[focus]),cy],"zoom":zoom*1.04}]});
            }
            notes.push(format!(
                "{framing} · {} · {} · {duration:.2}s",
                location.place,
                cues.iter()
                    .map(|c| match c.verb {
                        "left" | "right" => format!("{} walks {}", c.actor, c.verb),
                        _ => format!("{} {}", c.actor, c.verb),
                    })
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
            scenes.push(scene);
        }
    }
    Ok(scenes)
}
