//! A line-oriented ensemble script. Dialogue after the first colon is inert.
use super::*;
use locomotion::ensemble::sequence::speech_ms;

struct Cast<'a> {
    names: Vec<&'a str>,
    prop: Option<(&'static str, usize)>,
    holder: Option<usize>,
    handshake: bool,
}
impl Cast<'_> {
    fn actor(&self, name: &str) -> Result<usize> {
        self.names
            .iter()
            .position(|id| *id == name)
            .with_context(|| {
                format!(
                    "unknown actor {name}, expected one of {}",
                    self.names.join(", ")
                )
            })
    }

    fn beat(&mut self, line: &str) -> Result<Value> {
        if let Some((label, text)) = line.split_once(':') {
            let mut gesture = None;
            let (actor, emotion) = if let Some((name, mood)) = label.trim().split_once('(') {
                let mood = mood
                    .strip_suffix(')')
                    .context("close the emotion with )")?
                    .trim()
                    .to_ascii_lowercase();
                let mood = if let Some((face, pose)) = mood.split_once(',') {
                    let pose = pose.trim();
                    ensure!(
                        matches!(pose, "ask" | "explain" | "cheer" | "quiet" | "still"),
                        "unknown gesture {pose}"
                    );
                    gesture = Some(pose.to_owned());
                    face.trim().to_owned()
                } else {
                    mood
                };
                ensure!(
                    rig::FACES.contains(&mood.as_str()),
                    "unknown emotion {mood}"
                );
                (name.trim(), mood)
            } else {
                (label.trim(), "neutral".into())
            };
            self.actor(actor)?;
            let text = text.trim();
            ensure!(
                (1..=120).contains(&text.chars().count()),
                "dialogue must contain 1–120 characters"
            );
            let mut cue = json!({"speaker":actor,"emotion":emotion,"text":text});
            if let Some(g) = gesture {
                cue["gesture"] = json!(g);
            }
            return Ok(cue);
        }
        let words: Vec<_> = line.trim_end_matches('.').split_whitespace().collect();
        let lower = line.trim_end_matches('.').to_ascii_lowercase();
        let action = match lower.as_str() {
            "they enter" => "enter",
            "they exit" => "exit",
            "they meet" => "meet",
            "they sit" => "sit",
            "they stand" => "stand",
            "they wait" => "wait",
            "they part" => "part",
            "they react" => "react",
            "they shake hands" => {
                ensure!(self.names.len() == 2, "handshake requires a pair");
                ensure!(self.prop.is_none(), "handshake needs free hands");
                self.handshake = true;
                "handshake"
            }
            _ => match words.as_slice() {
                [actor, verb]
                    if verb.eq_ignore_ascii_case("sits") || verb.eq_ignore_ascii_case("stands") =>
                {
                    self.actor(actor)?;
                    return Ok(if verb.eq_ignore_ascii_case("sits") {
                        json!({"sit":actor})
                    } else {
                        json!({"stand":actor})
                    });
                }
                [actor, verb]
                    if verb.eq_ignore_ascii_case("enters")
                        || verb.eq_ignore_ascii_case("exits") =>
                {
                    self.actor(actor)?;
                    return Ok(if verb.eq_ignore_ascii_case("enters") {
                        json!({"enter":actor})
                    } else {
                        json!({"exit":actor})
                    });
                }
                [from, verb, to, article, kind]
                    if verb.eq_ignore_ascii_case("gives")
                        && matches!(article.to_ascii_lowercase().as_str(), "a" | "the") =>
                {
                    let receiver = self.actor(to)?;
                    let giver = self.actor(from)?;
                    ensure!(giver != receiver, "give to the other actor");
                    ensure!(!self.handshake, "handshake needs free hands");
                    let kind = match kind.to_ascii_lowercase().as_str() {
                        "ball" => "ball",
                        "star" => "star",
                        "box" => "box",
                        _ => bail!("give a ball, star or box"),
                    };
                    let (original, _) = self.prop.get_or_insert((kind, giver));
                    ensure!(
                        *original == kind,
                        "keep the same object throughout the script"
                    );
                    ensure!(
                        self.holder.is_none_or(|h| h == giver),
                        "{} holds the {kind}",
                        self.names[self.holder.unwrap_or(giver)]
                    );
                    self.holder = Some(receiver);
                    if self.names.len() > 2 {
                        // Relay through neighbors instead of stretching an arm across the cast.
                        let mut actions = vec![];
                        for step in 1..=giver.abs_diff(receiver) {
                            let i = if giver < receiver {
                                giver + step
                            } else {
                                giver - step
                            };
                            actions.push(json!({"pass":self.names[i]}));
                        }
                        return Ok(Value::Array(actions));
                    }
                    "pass"
                }
                _ => bail!(
                    "try They meet, They wait, They shake hands, They react, They part, a handoff or Name (happy): dialogue"
                ),
            },
        };
        Ok(json!(action))
    }
}

struct Setting {
    place: &'static str,
    time: &'static str,
    actions: Vec<Value>,
    costumes: BTreeMap<String, String>,
}

pub(super) fn expand(
    lines: &str,
    size: [u32; 2],
    reader: &mut Reader,
    envs: &mut Vec<Value>,
    notes: &mut Vec<String>,
) -> Result<Vec<Value>> {
    let mut lines = lines
        .lines()
        .enumerate()
        .map(|(i, s)| (i + 1, s.trim()))
        .filter(|(_, s)| !s.is_empty());
    let (_, header) = lines.next().context("missing Cast header")?;
    let list = header[4..].trim();
    let names: Vec<_> = if list.contains(',') {
        list.split(',').map(str::trim).collect()
    } else {
        let words: Vec<_> = list.split_whitespace().collect();
        let [a, and, b] = words.as_slice() else {
            bail!("try Cast Mira and Jay or Cast Mira, Jay, Lin")
        };
        ensure!(and.eq_ignore_ascii_case("and"), "join two names with and");
        vec![*a, *b]
    };
    let mut unique = BTreeSet::new();
    ensure!((2..=6).contains(&names.len()), "Cast needs 2–6 actors");
    for id in &names {
        ensure!(
            unique.insert(name(Some(id), "", 0)?),
            "duplicate actor {id}"
        );
    }
    let mut cast = Cast {
        names,
        prop: None,
        holder: None,
        handshake: false,
    };
    let mut locations: Vec<Setting> = vec![];
    let mut count = 0;
    for (number, line) in lines {
        reader.at = format!("script line {number}");
        ensure!(line.len() <= 512, "script line {number} exceeds 512 bytes");
        let words: Vec<_> = line.split_whitespace().collect();
        if words[0].eq_ignore_ascii_case("scene") && !line.contains(':') {
            ensure!(
                locations.last().is_none_or(|l| !l.actions.is_empty()),
                "script line {number}: previous scene is empty"
            );
            let header = reader.header(&words[1..]).context(reader.at.clone())?;
            ensure!(
                header.duration.is_none(),
                "script line {number}: omit duration for automatic timing"
            );
            locations.push(Setting {
                place: header.place,
                time: header.time,
                actions: vec![],
                costumes: BTreeMap::new(),
            });
            continue;
        }
        if locations.is_empty() {
            locations.push(Setting {
                place: "forest",
                time: "day",
                actions: vec![],
                costumes: BTreeMap::new(),
            });
        }
        if let [actor, verb, outfit] = words.as_slice()
            && verb.eq_ignore_ascii_case("wears")
            && !line.contains(':')
        {
            cast.actor(actor).context(reader.at.clone())?;
            let key = name(Some(outfit.trim_end_matches('.')), "", 0).context(reader.at.clone())?;
            let scene = locations.last_mut().unwrap();
            ensure!(
                scene.actions.is_empty(),
                "script line {number}: change costumes before scene action"
            );
            ensure!(
                scene.costumes.insert(actor.to_string(), key).is_none(),
                "script line {number}: duplicate costume for {actor}"
            );
            continue;
        }
        let actions = match cast.beat(line).context(reader.at.clone())? {
            Value::Array(actions) => actions,
            action => vec![action],
        };
        count += actions.len();
        ensure!(count <= 100, "maximum 100 script beats");
        locations.last_mut().unwrap().actions.extend(actions);
    }
    ensure!(
        locations.last().is_some_and(|l| !l.actions.is_empty()),
        "add dialogue or action after the header"
    );
    let mut scenes = vec![];
    for loc in locations {
        let id = format!("setting_{}_{}", loc.place, loc.time);
        if !envs.iter().any(|e| e["id"] == id) {
            envs.push(json!({"id":id,"landscape":loc.place,"time":loc.time,"seed":17}));
        }
        for (chunk, actions) in loc.actions.chunks(8).enumerate() {
            let duration = actions
                .iter()
                .map(|v| {
                    v.get("text")
                        .and_then(Value::as_str)
                        .map_or(1600, speech_ms)
                })
                .sum::<u64>() as f64
                / 1000.;
            let mut scene = json!({"environment":id,"duration":duration,"camera":{"auto":"balanced"},"sequence":{"actions":actions}});
            if chunk == 0 && !loc.costumes.is_empty() {
                scene["sequence"]["costumes"] = json!(loc.costumes);
            }
            if scenes.is_empty() {
                scene["sequence"]["cast"] = json!(cast.names);
                if let Some((kind, owner)) = cast.prop {
                    let key = [
                        "parcel", "parcel1", "parcel2", "parcel3", "parcel4", "parcel5", "parcel6",
                    ]
                    .into_iter()
                    .find(|id| !cast.names.contains(id))
                    .unwrap();
                    let scale = (size[0] as f64
                        / if cast.names.len() == 2 {
                            880.
                        } else {
                            cast.names.len() as f64 * 254.
                        })
                    .min(size[1] as f64 * 0.83 / 450.);
                    let prop = match kind {
                        "ball" => {
                            json!({"id":key,"kind":"circle","radius":24.*scale,"color":"#FC8143","gradient":"#C22752"})
                        }
                        "star" => {
                            json!({"id":key,"kind":"star","size":[60.*scale,60.*scale],"color":"#FFF28D","gradient":"#FFA120"})
                        }
                        _ => {
                            json!({"id":key,"kind":"rect","size":[55.*scale,45.*scale],"color":"#DA6347","gradient":"#FFBD66"})
                        }
                    };
                    scene["layers"] = json!([prop]);
                    scene["sequence"]["object"] = json!(key);
                    scene["sequence"]["owner"] = json!(cast.names[owner]);
                }
            } else {
                scene["sequence"]["continue"] = json!(true);
            }
            notes.push(format!(
                "{} at {} · {} beats · {duration:.2}s",
                loc.place,
                loc.time,
                actions.len()
            ));
            scenes.push(scene);
        }
    }
    Ok(scenes)
}
