//! Resolve adjacent shots to ordinary carry lists, linked walks and static
//! doors. No playback state is needed when seeking straight into a room.
use super::*;
mod objects;

#[derive(Default)]
pub(super) struct Link {
    commands: Vec<objects::Command>,
    pub keep: bool,
    pub exits: BTreeMap<String, String>,
    pub entries: BTreeMap<String, String>,
}

#[derive(Default)]
pub(super) struct Room {
    objects: BTreeMap<String, objects::Location>,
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
        objects: &BTreeMap<String, String>,
    ) -> Result<()> {
        if link.keep || !link.entries.is_empty() {
            let obj = scene.as_object_mut().unwrap();
            obj.remove("transition");
            obj.remove("transitionDuration");
        }
        let mut previous = std::mem::take(self);
        if scene.get("customFurniture").is_none() {
            ensure!(link.commands.is_empty(), "objects require named furniture");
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
        let layers = scene["layers"].as_array_mut().unwrap();
        for prop in layers.iter_mut().filter(|l| l["kind"] == "prop") {
            let id = prop["id"].as_str().unwrap().to_owned();
            if link.keep {
                *prop = previous
                    .props
                    .remove(&id)
                    .context("missing inherited furniture")?;
            }
            if link.entries.values().any(|v| v == &id) {
                ensure!(prop["prop"] == "door", "entry requires a door");
                prop["openDoor"] = json!(true);
            }
            self.props.insert(id, prop.clone());
        }
        for actor in layers.iter_mut().filter(|l| l.get("goTo").is_some()) {
            let who = actor["character"].as_str().unwrap().to_string();
            let target = actor["goTo"].as_str().unwrap().to_string();
            if link.keep {
                let (id, old) = previous
                    .visitors
                    .remove(&who)
                    .with_context(|| format!("{who} is not in the room"))?;
                ensure!(target != old, "{who} is already at {target}, omit the walk");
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
        self.stage_objects(scene, &link, previous.objects, size, objects)?;
        self.exits = link.exits;
        Ok(())
    }
}
