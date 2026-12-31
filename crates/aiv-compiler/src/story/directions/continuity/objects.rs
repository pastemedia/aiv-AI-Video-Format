//! Each object has its own name, independent of its artwork. Ownership follows a visitor only
//! through linked entrances, while table contents belong to the current room.
use super::*;

#[derive(PartialEq, Clone)]
pub(super) enum Location {
    Hand(String),
    Table(String),
}
use Location::*;

pub(super) enum Command {
    Add(String, Location),
    Use {
        who: String,
        item: String,
        action: String,
        door: Option<String>,
    },
    Pass {
        item: String,
        from: String,
        to: String,
    },
    Exchange {
        item: String,
        who: String,
        table: String,
        take: bool,
    },
}

impl Link {
    pub(in crate::story::directions) fn object(
        &mut self,
        first: &str,
        words: &[&str],
    ) -> Result<bool> {
        let kind = |s: &str| -> Result<String> {
            let id = s.to_ascii_lowercase();
            if matches!(id.as_str(), "book" | "gift" | "cup") {
                return Ok(id);
            }
            ensure!(s.len() <= 57, "object name exceeds 57 bytes");
            name(Some(s), "", 0)
        };
        if let Some(switch) = devices::Switch::parse(first, words)? {
            self.switches.push(switch);
            return Ok(true);
        }
        let command = match words {
            [door, with, key]
                if first.eq_ignore_ascii_case("lock") && with.eq_ignore_ascii_case("with") =>
            {
                ensure!(
                    self.locks
                        .insert(format!("item_{door}"), kind(key)?)
                        .is_none(),
                    "duplicate lock"
                );
                return Ok(true);
            }
            [verb, door, with, key]
                if verb.eq_ignore_ascii_case("unlocks") && with.eq_ignore_ascii_case("with") =>
            {
                Command::Use {
                    who: first.into(),
                    item: kind(key)?,
                    action: "unlocks".into(),
                    door: Some(format!("item_{door}")),
                }
            }
            [verb, item]
                if matches!(
                    verb.to_ascii_lowercase().as_str(),
                    "opens" | "closes" | "eats" | "drinks"
                ) =>
            {
                Command::Use {
                    who: first.into(),
                    item: kind(item)?,
                    action: verb.to_ascii_lowercase(),
                    door: None,
                }
            }
            [item, on, table]
                if first.eq_ignore_ascii_case("place") && on.eq_ignore_ascii_case("on") =>
            {
                Command::Add(kind(item)?, Table(format!("item_{table}")))
            }
            [verb, item] if verb.eq_ignore_ascii_case("carries") => {
                Command::Add(kind(item)?, Hand(first.into()))
            }
            [verb, item, to, who]
                if verb.eq_ignore_ascii_case("passes") && to.eq_ignore_ascii_case("to") =>
            {
                Command::Pass {
                    item: kind(item)?,
                    from: first.into(),
                    to: who.to_string(),
                }
            }
            [verb, item, prep, table]
                if verb.eq_ignore_ascii_case("takes") || verb.eq_ignore_ascii_case("puts") =>
            {
                let take = verb.eq_ignore_ascii_case("takes");
                ensure!(
                    prep.eq_ignore_ascii_case(if take { "from" } else { "on" }),
                    "try Mira takes book from desk or Mira puts book on desk"
                );
                Command::Exchange {
                    item: kind(item)?,
                    who: first.into(),
                    table: format!("item_{table}"),
                    take,
                }
            }
            _ => return Ok(false),
        };
        self.commands.push(command);
        Ok(true)
    }
}

impl Room {
    pub(super) fn stage_objects(
        &mut self,
        scene: &mut Value,
        link: &Link,
        previous: BTreeMap<String, Location>,
        [w, h]: [f64; 2],
        definitions: &devices::Catalog,
    ) -> Result<()> {
        let catalog = &definitions.objects;
        self.objects = previous
            .into_iter()
            .filter(|(_, loc)| {
                link.keep || matches!(loc,Hand(who) if link.entries.contains_key(who))
            })
            .collect();
        self.modes.retain(|id, _| self.objects.contains_key(id));
        self.states.retain(|id, _| self.objects.contains_key(id));
        let duration = ms(scene["duration"]
            .as_f64()
            .context("missing scene duration")?)?;
        let seconds = |at: u64| at as f64 / 1000.;
        let layers = scene["layers"].as_array_mut().unwrap();
        let mut changes = BTreeMap::new();
        let mut actions = BTreeMap::new();
        let mut consumed = Vec::new();
        let mut passes = BTreeMap::new();
        let mut exchanges = BTreeMap::new();
        let mut touched = std::collections::BTreeSet::new();
        let mut busy = Vec::new();
        for cmd in &link.commands {
            let (item, location) = match cmd {
                Command::Use {
                    who,
                    item,
                    action,
                    door,
                } => {
                    ensure!(touched.insert(item), "one action per object per scene");
                    let (id, at) = self
                        .visitors
                        .get(who)
                        .context("unknown visitor for object action")?;
                    ensure!(
                        link.keep && !layers.iter().any(|l| l["id"] == *id),
                        "use Continue with a stationary visitor"
                    );
                    ensure!(
                        self.objects.get(item) == Some(&Hand(who.clone())),
                        "{who} must hold {item}"
                    );
                    let source = catalog.get(item).unwrap_or(item);
                    let current = self.states.get(item).unwrap_or(source).clone();
                    match (action.as_str(), current.as_str()) {
                        ("opens", "book" | "box") | ("closes", "openbook" | "openbox") => {
                            let next = if action == "opens" {
                                format!("open{current}")
                            } else {
                                current[4..].to_string()
                            };
                            self.states.insert(item.clone(), next);
                            changes.insert(item, current);
                        }
                        ("unlocks", _) => {
                            let door = door.as_ref().context("missing door")?;
                            ensure!(
                                at == door && self.locks.get(door) == Some(item),
                                "walk to the locked door and use its matching key"
                            );
                            self.locks.remove(door);
                            let prop = self.props.get_mut(door).context("missing locked door")?;
                            prop["prop"] = json!("door");
                            let layer = layers
                                .iter_mut()
                                .find(|l| l["id"] == *door)
                                .context("missing lock layer")?;
                            *layer = prop.clone();
                            layer["changeFrom"] = json!("lockeddoor");
                            actions.insert(item, "unlock");
                        }
                        ("eats", "apple") => {
                            actions.insert(item, "eat");
                            consumed.push(item);
                        }
                        ("drinks", "cup") => {
                            actions.insert(item, "drink");
                        }
                        _ => bail!("cannot use {action} on {item} in state {current}"),
                    }
                    continue;
                }
                Command::Add(item, loc) => {
                    ensure!(!self.objects.contains_key(item), "{item} already exists");
                    (item, loc.clone())
                }
                Command::Pass { item, from, to } => {
                    let source = Hand(from.clone());
                    ensure!(
                        from != to && self.objects.get(item) == Some(&source),
                        "{from} must hold {item} to pass it to another visitor"
                    );
                    for visitor in [from, to] {
                        let (id, _) = self
                            .visitors
                            .get(visitor)
                            .with_context(|| format!("unknown visitor {visitor}"))?;
                        ensure!(
                            link.keep && !layers.iter().any(|l| l["id"] == *id),
                            "use Continue with stationary visitors for a pass"
                        );
                    }
                    busy.push(source);
                    passes.insert(item.clone(), (from, to));
                    (item, Hand(to.clone()))
                }
                Command::Exchange {
                    item,
                    who,
                    table,
                    take,
                } => {
                    let (id, at) = self
                        .visitors
                        .get(who)
                        .context("unknown visitor for exchange")?;
                    ensure!(
                        link.keep && at == table && !layers.iter().any(|l| l["id"] == *id),
                        "use Continue after {who} walks to {table}"
                    );
                    let hand = Hand(who.clone());
                    let surface = Table(table.clone());
                    let (from, to) = if *take {
                        (surface, hand)
                    } else {
                        (hand, surface)
                    };
                    ensure!(
                        self.objects.get(item) == Some(&from),
                        "{item} is not at the requested source"
                    );
                    busy.push(from);
                    exchanges.insert(item.clone(), (who, table, *take));
                    (item, to)
                }
            };
            ensure!(touched.insert(item), "one action per object per scene");
            ensure!(
                !busy.contains(&location) && !self.objects.values().any(|v| v == &location),
                "visitor or table is occupied"
            );
            self.objects.insert(item.clone(), location);
        }
        let mut cues = devices::Effects::default();
        if !link.switches.is_empty() {
            ensure!(link.keep, "use Continue for device actions");
            for switch in &link.switches {
                let (id, at) = self
                    .visitors
                    .get(&switch.who)
                    .context("unknown switch operator")?;
                ensure!(
                    !layers.iter().any(|l| l["id"] == *id),
                    "operate a device while stationary"
                );
                ensure!(
                    matches!(self.objects.get(&switch.item),Some(Hand(owner)) if owner==&switch.who)
                        || matches!(self.objects.get(&switch.item),Some(Table(table)) if table==at),
                    "hold {} or walk to its table first",
                    switch.item
                );
                cues.trigger(switch, definitions, &self.modes)?;
            }
            for item in cues.next.keys() {
                ensure!(
                    self.objects.contains_key(item) && !touched.contains(item),
                    "device {item} must be present and idle"
                );
                if let Hand(who) = &self.objects[item] {
                    ensure!(
                        self.visitors
                            .get(who)
                            .is_some_and(|(id, _)| !layers.iter().any(|l| l["id"] == *id)),
                        "device {item} requires a stationary holder"
                    );
                }
            }
        }
        let unit = (w / 1280.).min(h / 720.);
        for (kind, loc) in &self.objects {
            let source = self
                .states
                .get(kind)
                .or_else(|| catalog.get(kind))
                .unwrap_or(kind);
            let mut item =
                json!({"id":format!("object_{kind}"),"size":[80.*unit,64.*unit],"depth":10});
            if matches!(
                source.as_str(),
                "book"
                    | "gift"
                    | "cup"
                    | "apple"
                    | "key"
                    | "box"
                    | "openbook"
                    | "openbox"
                    | "emptycup"
            ) {
                item["kind"] = json!("prop");
                item["prop"] = json!(source);
            } else {
                ensure!(
                    catalog.contains_key(kind),
                    "unknown object {kind}, use book, gift, cup or declare artwork"
                );
                item["kind"] = json!("image");
                item["asset"] = json!(source.strip_prefix('@').unwrap_or(source));
            }
            if let Some(device) = definitions.types.get(kind) {
                let current = self
                    .modes
                    .entry(kind.clone())
                    .or_insert_with(|| device.initial.clone());
                if let Some(next) = cues.next.get(kind) {
                    let at = cues.times[kind];
                    ensure!(at + 120 <= duration, "allow 0.12s for {kind} to change");
                    if at > 0 {
                        item["crossfadeAt"] = json!(seconds(at));
                    }
                    item["crossfadeFrom"] = json!(device.states[current].art);
                    *current = next.clone();
                }
                item["asset"] = json!(device.states[current].art);
            }
            let (holder, table) = if let Some((from, to)) = passes.get(kind) {
                item["passTo"] = json!(self.visitors[*to].0);
                (Some(*from), None)
            } else if let Some((who, table, take)) = exchanges.get(kind) {
                item["exchange"] = json!(if *take { "take" } else { "put" });
                (Some(*who), Some(*table))
            } else {
                match loc {
                    Hand(who) => (Some(who), None),
                    Table(table) => (None, Some(table)),
                }
            };
            if let Some(who) = holder {
                let id = self
                    .visitors
                    .get(who)
                    .map(|v| v.0.as_str())
                    .or_else(|| {
                        layers
                            .iter()
                            .find(|l| l["character"] == *who)
                            .and_then(|l| l["id"].as_str())
                    })
                    .with_context(|| format!("{who} is not in the room"))?;
                item["heldBy"] = json!(id);
            }
            if let Some(table) = table {
                let desk = self
                    .props
                    .get(table)
                    .context("place the named table first")?;
                ensure!(desk["prop"] == "table", "objects require a table");
                let [x, y]: [f64; 2] = serde_json::from_value(desk["center"].clone())?;
                let height = desk["size"][1].as_f64().unwrap();
                item["center"] = json!([x, y - height * 0.4 - 32. * unit]);
            }
            if let Some(old) = changes.get(kind) {
                item["changeFrom"] = json!(old);
            }
            if let Some(action) = actions.get(kind) {
                item["exchange"] = json!(action);
            }
            layers.push(item);
        }
        let mut reactions = Vec::new();
        cues.reactions.sort();
        for (at, who, face) in cues.reactions {
            let (actor, _) = self
                .visitors
                .get(&who)
                .with_context(|| format!("unknown reactor {who}"))?;
            ensure!(
                !layers.iter().any(|l| l["id"] == *actor),
                "reaction requires a stationary visitor"
            );
            reactions.push(json!({"actor":actor,"at":seconds(at),"name":face}));
        }
        if !reactions.is_empty() {
            scene["reactions"] = Value::Array(reactions);
        }
        cues.sounds.sort();
        for (at, sound) in cues.sounds {
            if scene.get("audio").is_none() {
                scene["audio"] = json!([]);
            }
            scene["audio"]
                .as_array_mut()
                .context("expected audio list")?
                .push(json!({"sound":sound,"at":seconds(at)}));
        }
        if let Some((at, lights)) = cues.lights {
            if at > 0 && self.dark == lights {
                scene["lightsAt"] = json!(seconds(at));
            }
            ensure!(
                link.dark.is_none(),
                "do not combine triggered lighting with Lights"
            );
            self.dark = !lights;
            scene["lightsOff"] = json!(self.dark);
        }
        if let Some((at, weather)) = cues.weather {
            let prior = self.weather.clone().unwrap_or(json!("clear"));
            if at > 0 && prior != weather {
                scene["weatherAt"] = json!(seconds(at));
                scene["weatherFrom"] = prior;
            }
            scene["weather"] = json!(weather);
            self.weather = Some(json!(weather));
        }
        for id in consumed {
            self.objects.remove(id);
        }
        for (id, action) in actions {
            if action == "drink" {
                self.states.insert(id.clone(), "emptycup".into());
            }
        }
        Ok(())
    }
}
