//! Resolve adjacent shots to ordinary carry lists, linked walks and static
//! doors. No playback state is needed when seeking straight into a room.
use super::*;
mod objects;

#[derive(Default)]
pub(super) struct Link {
    commands: Vec<objects::Command>,
    pub switches: Vec<devices::Switch>,
    pub dark: Option<bool>,
    locks: BTreeMap<String, String>,
    pub keep: bool,
    pub exits: BTreeMap<String, String>,
    pub entries: BTreeMap<String, String>,
}

#[derive(Default)]
pub(super) struct Room {
    objects: BTreeMap<String, objects::Location>,
    states: BTreeMap<String, String>,
    modes: BTreeMap<String, String>,
    locks: BTreeMap<String, String>,
    dark: bool,
    props: BTreeMap<String, Value>,
    visitors: BTreeMap<String, (String, String)>,
    exits: BTreeMap<String, String>,
    weather: Option<Value>,
}

impl Room {
    pub(super) fn connect(
        &mut self,
        scene: &mut Value,
        link: Link,
        size: [f64; 2],
        catalog: &devices::Catalog,
    ) -> Result<()> {
        if link.keep || !link.entries.is_empty() {
            let obj = scene.as_object_mut().unwrap();
            obj.remove("transition");
            obj.remove("transitionDuration");
        }
        let mut previous = std::mem::take(self);
        let explicit_weather = scene.get("weather").cloned();
        self.dark = link.dark.unwrap_or(link.keep && previous.dark);
        if self.dark {
            scene["lightsOff"] = json!(true);
        }
        if scene.get("customFurniture").is_none() {
            ensure!(
                link.commands.is_empty() && link.locks.is_empty() && link.switches.is_empty(),
                "objects require named furniture"
            );
            return Ok(());
        }
        if link.keep {
            ensure!(
                link.entries.is_empty(),
                "enter through a door in a new Scene"
            );
            if scene.get("weather").is_none()
                && let Some(w) = previous.weather.take()
            {
                scene["weather"] = w;
            }
        }
        self.weather = scene.get("weather").cloned();
        if link.keep {
            self.locks = previous.locks;
        }
        for (door, key) in &link.locks {
            ensure!(
                self.locks.insert(door.clone(), key.clone()).is_none(),
                "door already locked"
            );
        }
        let layers = scene["layers"].as_array_mut().unwrap();
        for prop in layers.iter_mut().filter(|l| l["kind"] == "prop") {
            let id = prop["id"].as_str().unwrap().to_owned();
            if link.keep {
                *prop = previous
                    .props
                    .remove(&id)
                    .context("missing inherited furniture")?;
            }
            if link.locks.contains_key(&id) {
                ensure!(
                    prop["prop"] == "door" && prop.get("openDoor").is_none(),
                    "lock a closed door"
                );
                prop["prop"] = json!("lockeddoor");
            }
            if link.entries.values().any(|v| v == &id) {
                ensure!(prop["prop"] == "door", "entry requires a door");
                prop["openDoor"] = json!(true);
            }
            self.props.insert(id, prop.clone());
        }
        ensure!(
            self.locks.keys().all(|id| self.props.contains_key(id)),
            "unknown door to lock"
        );
        for actor in layers.iter_mut().filter(|l| l.get("goTo").is_some()) {
            let who = actor["character"].as_str().unwrap().to_string();
            let target = actor["goTo"].as_str().unwrap().to_string();
            if link.keep {
                let (id, old) = previous
                    .visitors
                    .remove(&who)
                    .with_context(|| format!("{who} is not in the room"))?;
                ensure!(
                    target != old || link.exits.contains_key(&who),
                    "{who} is already at {target}, omit the walk"
                );
                actor["id"] = json!(id);
                actor["resumeFrom"] = json!(id);
            }
            if let Some(entry) = link.entries.get(&who) {
                ensure!(
                    previous.exits.get(&who) == Some(entry),
                    "{who} must exit via the same door in the preceding scene"
                );
                ensure!(
                    !link.entries.values().any(|door| door == &target),
                    "leave entry doors clear"
                );
                let door = self
                    .props
                    .get(entry)
                    .context("place the matching entry door")?;
                actor["center"][0] = door["center"][0].clone();
            }
            let prop = self.props.get_mut(&target).context("unknown named prop")?;
            if link.exits.contains_key(&who) {
                ensure!(
                    !self.locks.contains_key(&target),
                    "unlock {target} before exiting"
                );
                ensure!(prop["prop"] == "door", "exit requires a door");
                actor["exitDoor"] = json!(true);
            } else {
                self.visitors
                    .insert(who, (actor["id"].as_str().unwrap().to_string(), target));
            }
            if prop["prop"] == "door" {
                prop["openDoor"] = json!(true);
            }
        }
        if link.keep && !previous.visitors.is_empty() {
            let mut carry = Vec::new();
            for (who, (id, target)) in previous.visitors {
                ensure!(
                    !layers.iter().any(|l| l["goTo"] == target),
                    "destination {target} is occupied by {who}"
                );
                carry.push(id.clone());
                self.visitors.insert(who, (id, target));
            }
            scene["carry"] = json!(carry);
        }
        self.states = previous.states;
        self.modes = previous.modes;
        self.stage_objects(scene, &link, previous.objects, size, catalog)?;
        ensure!(
            explicit_weather.is_none() || explicit_weather == self.weather,
            "conflicting weather trigger and Weather command"
        );
        self.exits = link.exits;
        Ok(())
    }
}
