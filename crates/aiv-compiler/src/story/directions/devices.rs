//! A bounded, declarative graph. Resolve each activation before rendering.
// One write per device per shot rejects both cycles and conflicting triggers.
use super::*;
use std::collections::VecDeque;

pub(in crate::story) type Devices = BTreeMap<String, Device>;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::story) struct Device {
    pub initial: String,
    pub states: BTreeMap<String, State>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::story) struct State {
    pub art: String,
    #[serde(default)]
    delay: f64,
    sound: Option<String>,
    react: Option<String>,
    reactor: Option<String>,
    #[serde(default, rename = "reactionDelay")]
    reaction_delay: f64,
    lights: Option<bool>,
    weather: Option<String>,
    #[serde(default)]
    set: BTreeMap<String, String>,
}

pub(in crate::story) fn device_art(devices: &Devices) -> impl Iterator<Item = &String> {
    devices
        .values()
        .flat_map(|d| d.states.values().map(|s| &s.art))
}

pub(in crate::story) fn validate_devices(story: &Story) -> Result<()> {
    ensure!(story.devices.len() <= 32, "maximum 32 devices");
    for (id, device) in &story.devices {
        name(Some(id), "", 0)?;
        ensure!(
            id.len() <= 57
                && !matches!(
                    id.to_ascii_lowercase().as_str(),
                    "book" | "cup" | "gift" | "key" | "box" | "apple"
                ),
            "invalid or reserved device name {id}"
        );
        ensure!(
            (2..=16).contains(&device.states.len()) && device.states.contains_key(&device.initial),
            "device {id} needs 2–16 states including its initial state"
        );
        for (mode, state) in &device.states {
            name(Some(mode), "", 0)?;
            ensure!(
                story.art.iter().any(|art| art.id == state.art),
                "unknown artwork {} for {id}.{mode}",
                state.art
            );
            ensure!(
                matches!(
                    state.weather.as_deref(),
                    None | Some("rain" | "snow" | "clear")
                ),
                "invalid weather for {id}.{mode}"
            );
            ms(state.delay)?;
            ms(state.reaction_delay)?;
            ensure!(
                matches!(
                    state.sound.as_deref(),
                    None | Some("click" | "whoosh" | "pop" | "wind")
                ),
                "unknown device sound for {id}.{mode}"
            );
            if let Some(face) = &state.react {
                ensure!(
                    rig::FACES.contains(&face.as_str()),
                    "unknown reaction {face}"
                );
                if let Some(actor) = &state.reactor {
                    name(Some(actor), "", 0)?;
                }
            } else {
                ensure!(
                    state.reactor.is_none() && state.reaction_delay == 0.,
                    "reactor and reactionDelay require react"
                );
            }
            ensure!(state.set.len() <= 16, "too many triggers on {id}.{mode}");
            for (target, next) in &state.set {
                name(Some(target), "", 0)?;
                name(Some(next), "", 0)?;
            }
        }
    }
    Ok(())
}

pub(super) struct Catalog<'a> {
    pub objects: BTreeMap<String, String>,
    pub types: BTreeMap<String, &'a Device>,
}

impl Catalog<'_> {
    pub fn validate(&self) -> Result<()> {
        for device in self.types.values() {
            for state in device.states.values() {
                for (target, next) in &state.set {
                    ensure!(
                        self.types
                            .get(target)
                            .is_some_and(|d| d.states.contains_key(next)),
                        "unknown trigger target {target}.{next}"
                    );
                }
            }
        }
        Ok(())
    }
}

pub(super) struct Switch {
    pub at: u64,
    pub who: String,
    pub item: String,
    mode: Option<String>,
}

impl Switch {
    pub fn parse(who: &str, words: &[&str]) -> Result<Option<Self>> {
        let (item, mode) = match words {
            [v, item] if v.eq_ignore_ascii_case("presses") => (*item, None),
            [v, item, to, state]
                if v.eq_ignore_ascii_case("sets") && to.eq_ignore_ascii_case("to") =>
            {
                (*item, Some(name(Some(state), "", 0)?))
            }
            [v, item, state] if v.eq_ignore_ascii_case("switches") => {
                (*item, Some(name(Some(state), "", 0)?))
            }
            _ => return Ok(None),
        };
        Ok(Some(Self {
            at: 0,
            who: name(Some(who), "", 0)?,
            item: name(Some(item), "", 0)?,
            mode,
        }))
    }
}

#[derive(Default)]
pub(super) struct Effects {
    pub next: BTreeMap<String, String>,
    pub times: BTreeMap<String, u64>,
    pub lights: Option<(u64, bool)>,
    pub weather: Option<(u64, String)>,
    pub sounds: Vec<(u64, String)>,
    pub reactions: Vec<(u64, String, String)>,
}
impl Effects {
    pub fn trigger(
        &mut self,
        command: &Switch,
        catalog: &Catalog,
        modes: &BTreeMap<String, String>,
    ) -> Result<()> {
        let mut queue = VecDeque::from([(command.item.clone(), command.mode.clone(), command.at)]);
        while let Some((id, request, start)) = queue.pop_front() {
            ensure!(
                !self.next.contains_key(&id),
                "trigger cycle or duplicate change to {id}"
            );
            let device = catalog
                .types
                .get(&id)
                .with_context(|| format!("unknown device {id}"))?;
            let old = modes
                .get(&id)
                .with_context(|| format!("device {id} is not present"))?;
            let next = if let Some(mode) = request {
                mode
            } else {
                ensure!(device.states.len() == 2, "use sets {id} to a named state");
                device.states.keys().find(|v| *v != old).unwrap().clone()
            };
            let state = device
                .states
                .get(&next)
                .with_context(|| format!("unknown state {id}.{next}"))?;
            ensure!(&next != old, "{id} is already {next}");
            let at = start + ms(state.delay)?;
            self.times.insert(id.clone(), at);
            self.next.insert(id, next);
            if let Some(sound) = &state.sound {
                self.sounds.push((at, sound.clone()));
            }
            if let Some(face) = &state.react {
                let who = state.reactor.as_ref().unwrap_or(&command.who);
                self.reactions
                    .push((at + ms(state.reaction_delay)?, who.clone(), face.clone()));
            }
            if let Some(lights) = state.lights {
                ensure!(
                    self.lights.replace((at, lights)).is_none(),
                    "multiple lighting triggers"
                );
            }
            if let Some(weather) = &state.weather {
                ensure!(
                    self.weather.replace((at, weather.clone())).is_none(),
                    "multiple weather triggers"
                );
            }
            queue.extend(
                state
                    .set
                    .iter()
                    .map(|(k, v)| (k.clone(), Some(v.clone()), at)),
            );
        }
        Ok(())
    }
}
