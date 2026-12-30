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
        let command = match words {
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
        catalog: &BTreeMap<String, String>,
    ) -> Result<()> {
        self.objects = previous
            .into_iter()
            .filter(|(_, loc)| {
                link.keep || matches!(loc,Hand(who) if link.entries.contains_key(who))
            })
            .collect();
        let layers = scene["layers"].as_array_mut().unwrap();
        let mut passes = BTreeMap::new();
        let mut exchanges = BTreeMap::new();
        let mut touched = std::collections::BTreeSet::new();
        let mut busy = Vec::new();
        for cmd in &link.commands {
            let (item, location) = match cmd {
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
        let unit = (w / 1280.).min(h / 720.);
        for (kind, loc) in &self.objects {
            let source = catalog.get(kind).unwrap_or(kind);
            let mut item =
                json!({"id":format!("object_{kind}"),"size":[80.*unit,64.*unit],"depth":10});
            if matches!(source.as_str(), "book" | "gift" | "cup") {
                item["kind"] = json!("prop");
                item["prop"] = json!(source);
            } else {
                ensure!(
                    catalog.contains_key(kind),
                    "unknown object {kind}, use book, gift, cup or declare artwork"
                );
                item["kind"] = json!("image");
                item["asset"] = json!(source);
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
            layers.push(item);
        }
        Ok(())
    }
}
