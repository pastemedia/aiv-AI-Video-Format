//! A line-oriented two-person script. Dialogue after the first colon is inert.
use super::*;
use locomotion::ensemble::sequence::speech_ms;

struct Cast<'a> {
    names: [&'a str; 2],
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
                    "unknown actor {name}, expected {} or {}",
                    self.names[0], self.names[1]
                )
            })
    }

    fn beat(&mut self, line: &str) -> Result<Value> {
        if let Some((label, text)) = line.split_once(':') {
            let (actor, emotion) = if let Some((name, mood)) = label.trim().split_once('(') {
                let mood = mood
                    .strip_suffix(')')
                    .context("close the emotion with )")?
                    .trim()
                    .to_ascii_lowercase();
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
            return Ok(json!({"speaker":actor,"emotion":emotion,"text":text}));
        }
        let words: Vec<_> = line.trim_end_matches('.').split_whitespace().collect();
        let lower = line.trim_end_matches('.').to_ascii_lowercase();
        let action = match lower.as_str() {
            "they meet" => "meet",
            "they wait" => "wait",
            "they part" => "part",
            "they react" => "react",
            "they shake hands" => {
                ensure!(self.prop.is_none(), "handshake needs free hands");
                self.handshake = true;
                "handshake"
            }
            _ => match words.as_slice() {
                [from, verb, to, article, kind]
                    if verb.eq_ignore_ascii_case("gives")
                        && matches!(article.to_ascii_lowercase().as_str(), "a" | "the") =>
                {
                    let giver = self.actor(from)?;
                    ensure!(giver != self.actor(to)?, "give to the other actor");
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
                        self.names[1 - giver]
                    );
                    self.holder = Some(1 - giver);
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
    let words: Vec<_> = header.split_whitespace().collect();
    let [_, left, and, right] = words.as_slice() else {
        bail!("try Cast Mira and Jay")
    };
    ensure!(
        and.eq_ignore_ascii_case("and") && left != right,
        "Cast needs two distinct names joined by and"
    );
    for id in [left, right] {
        name(Some(id), "", 0)?;
    }
    let mut cast = Cast {
        names: [left, right],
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
            });
            continue;
        }
        if locations.is_empty() {
            locations.push(Setting {
                place: "forest",
                time: "day",
                actions: vec![],
            });
        }
        count += 1;
        ensure!(count <= 100, "maximum 100 script beats");
        let action = cast.beat(line).context(reader.at.clone())?;
        locations.last_mut().unwrap().actions.push(action);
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
        for actions in loc.actions.chunks(8) {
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
            if scenes.is_empty() {
                scene["sequence"]["cast"] = json!(cast.names);
                if let Some((kind, owner)) = cast.prop {
                    let key = ["parcel", "parcel1", "parcel2"]
                        .into_iter()
                        .find(|id| !cast.names.contains(id))
                        .unwrap();
                    let scale = (size[0] as f64 / 880.).min(size[1] as f64 * 0.83 / 450.);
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
