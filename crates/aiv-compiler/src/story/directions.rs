//! A small, offline direction language. Only closed sets of keywords are repaired.
use super::*;
mod cast;
mod continuity;
mod devices;
pub(super) use devices::{Devices, device_art, validate_devices};
mod layout;
mod narrative;
pub(super) fn is_cast(lines: &str) -> bool {
    lines
        .split_whitespace()
        .next()
        .is_some_and(|w| w.eq_ignore_ascii_case("cast"))
}
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[derive(serde::Serialize)]
pub struct Plan {
    pub storyboard: String,
    pub corrections: Vec<String>,
    pub shots: Vec<String>,
}

fn one_edit(a: &str, b: &str) -> bool {
    if !a.is_ascii() || a.len() < 3 || a.len().abs_diff(b.len()) > 1 {
        return false;
    }
    let (a, b) = if a.len() >= b.len() {
        (a.as_bytes(), b.as_bytes())
    } else {
        (b.as_bytes(), a.as_bytes())
    };
    let i = a.iter().zip(b).take_while(|(u, v)| u == v).count();
    if a.len() != b.len() {
        return a[i + 1..] == b[i..];
    }
    i < a.len()
        && (a[i + 1..] == b[i + 1..]
            || (i + 1 < a.len()
                && a[i] == b[i + 1]
                && a[i + 1] == b[i]
                && a[i + 2..] == b[i + 2..]))
}
#[derive(Default)]
struct Reader {
    at: String,
    corrections: Vec<String>,
    count: usize,
}
impl Reader {
    fn word(&mut self, s: &str, choices: &[&'static str]) -> Result<&'static str> {
        let lower = s.to_ascii_lowercase();
        if let Some(&v) = choices.iter().find(|&&v| v == lower) {
            return Ok(v);
        }
        let mut matches = choices.iter().copied().filter(|v| one_edit(&lower, v));
        if let Some(v) = matches.next()
            && matches.next().is_none()
        {
            self.corrections.push(format!("{}: {s} → {v}", self.at));
            return Ok(v);
        }
        bail!("unexpected '{s}', expected {}", choices.join(", "))
    }
    fn header(&mut self, words: &[&str]) -> Result<Shot> {
        let [place, rest @ ..] = words else {
            bail!("try Scene forest at sunset")
        };
        let place = self.word(
            place,
            &[
                "city",
                "forest",
                "mountains",
                "harbor",
                "library",
                "cafe",
                "classroom",
                "lounge",
            ],
        )?;
        let (time, rest) = match rest {
            [at, time, rest @ ..] if at.eq_ignore_ascii_case("at") => {
                (self.word(time, &["day", "night", "sunset"])?, rest)
            }
            _ => ("day", rest),
        };
        let duration = match rest {
            [] => None,
            [f, n] if f.eq_ignore_ascii_case("for") => {
                let v = n
                    .strip_suffix(['s', 'S'])
                    .unwrap_or(n)
                    .parse::<f64>()
                    .context("try for 3s")?;
                ensure!((1.0..=30.).contains(&v), "duration must be 1–30 seconds");
                Some(ms(v)? as f64 / 1000.)
            }
            _ => bail!("try Scene forest at sunset for 3s"),
        };
        Ok(Shot {
            place,
            time,
            duration,
            ..Default::default()
        })
    }
    fn cue(&mut self, shot: &mut Shot, line: &str) -> Result<()> {
        self.count += 1;
        ensure!(self.count <= 512, "maximum 512 expanded instructions");
        let words: Vec<_> = line.split_whitespace().collect();
        let (first, rest) = words.split_first().context("empty instruction")?;
        if first.eq_ignore_ascii_case("group") {
            ensure!(
                (3..=4).contains(&rest.len())
                    && shot.subjects.is_empty()
                    && shot.furniture.is_empty(),
                "use Group Mira Kai Jo before actions in a fresh Scene"
            );
            for member in rest {
                let id = name(Some(member), "", 0)?;
                ensure!(
                    !id.eq_ignore_ascii_case("everyone") && !shot.group.contains(&id),
                    "duplicate or reserved group member {id}"
                );
                shot.group.push(id.clone());
                shot.subjects.push(Subject::Actor(id, "perform"));
            }
            return Ok(());
        }
        if first.eq_ignore_ascii_case("at") {
            let [time, who, action @ ..] = rest else {
                bail!("use At 0.4s Mira presses remote")
            };
            let at = ms(time
                .strip_suffix(['s', 'S'])
                .context("use seconds like 0.4s")?
                .parse()?)?;
            if shot.movement(at, who, action)? {
                return Ok(());
            }
            if shot.perform(Some(at), who, action)? {
                return Ok(());
            }
            if who.eq_ignore_ascii_case("camera") {
                return shot.camera(at, action);
            }
            let mut cue = devices::Switch::parse(who, action)?
                .context("At requires Camera, a performance or a device action")?;
            cue.at = at;
            shot.link.switches.push(cue);
            return Ok(());
        }
        if first.eq_ignore_ascii_case("camera") {
            return shot.camera(0, rest);
        }
        if first.eq_ignore_ascii_case("prop") && rest.len() == 3 {
            let id = rest[0].to_ascii_lowercase();
            ensure!(
                matches!(id.as_str(), "gift" | "box" | "cup" | "apple" | "book")
                    && rest[1].eq_ignore_ascii_case("at"),
                "use Prop gift at 85%"
            );
            let x = blocking::percent(rest[2])?;
            ensure!(
                shot.landmarks.insert(id.clone(), x).is_none(),
                "duplicate prop {id}"
            );
            return Ok(());
        }
        if shot.movement(0, first, rest)? {
            return Ok(());
        }
        if shot.perform(None, first, rest)? {
            return Ok(());
        }
        if first.eq_ignore_ascii_case("lights") && rest.len() == 1 {
            ensure!(
                matches!(shot.place, "library" | "cafe" | "classroom" | "lounge"),
                "Lights requires an indoor scene"
            );
            let off = self.word(rest[0], &["on", "off"])? == "off";
            ensure!(shot.link.dark.replace(off).is_none(), "duplicate Lights");
            return Ok(());
        }
        if !["title", "subtitle"]
            .iter()
            .any(|cmd| first.eq_ignore_ascii_case(cmd))
            && shot.link.object(first, rest)?
        {
            return Ok(());
        }
        if first.eq_ignore_ascii_case("place") && rest.len() == 4 {
            return shot.place_item(rest);
        }
        if let [verb, to, id] = rest
            && verb.eq_ignore_ascii_case("walks")
            && to.eq_ignore_ascii_case("to")
        {
            return shot.assign(first, id);
        }
        if let [verb, via, door] = rest
            && verb.eq_ignore_ascii_case("exits")
            && via.eq_ignore_ascii_case("via")
        {
            shot.assign(first, door)?;
            shot.link
                .exits
                .insert(first.to_string(), format!("item_{door}"));
            return Ok(());
        }
        if let [verb, via, door, to, target] = rest
            && verb.eq_ignore_ascii_case("enters")
            && via.eq_ignore_ascii_case("via")
            && to.eq_ignore_ascii_case("to")
        {
            shot.assign(first, target)?;
            shot.link
                .entries
                .insert(first.to_string(), format!("item_{door}"));
            return Ok(());
        }
        let verbs = ["waves", "bows", "cheers", "walks", "nods"];
        let commands = ["title", "subtitle", "weather", "zoom", "show"];
        // A literal actor verb takes priority over approximate command matching.
        if !commands.iter().any(|w| first.eq_ignore_ascii_case(w))
            && !rest.is_empty()
            && (verbs.iter().any(|w| rest[0].eq_ignore_ascii_case(w))
                || !commands
                    .iter()
                    .any(|w| one_edit(&first.to_ascii_lowercase(), w)))
        {
            name(Some(first), "", 0)?;
            let verb = self.word(rest[0], &verbs)?;
            let action = match (verb, rest) {
                ("walks", [_, to, the, target])
                    if to.eq_ignore_ascii_case("to") && the.eq_ignore_ascii_case("the") =>
                {
                    ensure!(
                        matches!(shot.place, "library" | "cafe" | "classroom" | "lounge"),
                        "walking to furniture requires an indoor scene"
                    );
                    self.word(target, &["door", "chair", "table"])?
                }
                ("walks", [_, side]) => self.word(side, &["left", "right"])?,
                ("walks", _) => bail!("try Mira walks right"),
                (_, [_]) => verb,
                _ => bail!("one action per actor, e.g. Mira waves"),
            };
            ensure!(
                !shot
                    .subjects
                    .iter()
                    .any(|s| matches!(s,Subject::Actor(a,_) if a==first)),
                "duplicate actor {first}"
            );
            shot.subjects
                .push(Subject::Actor(first.to_string(), action));
        } else {
            let command = self.word(first, &commands)?;
            match (command, rest) {
                ("title" | "subtitle", _) => {
                    let text = line[first.len()..].trim();
                    ensure!(
                        (1..=48).contains(&text.chars().count()),
                        "use 1–48 characters for {command}"
                    );
                    let dst = if command == "title" {
                        &mut shot.title
                    } else {
                        &mut shot.subtitle
                    };
                    ensure!(dst.replace(text.into()).is_none(), "duplicate {command}");
                }
                ("zoom", [direction]) => {
                    ensure!(
                        shot.zoom.is_none() && !shot.automatic && shot.shots.is_empty(),
                        "duplicate zoom or conflicting camera"
                    );
                    shot.zoom = Some(self.word(direction, &["in", "out"])?)
                }
                ("weather", [kind]) => {
                    ensure!(shot.weather.is_none(), "duplicate weather");
                    shot.weather = Some(self.word(kind, &["snow", "rain", "clear"])?)
                }
                ("show", [paint, shape]) => {
                    let color = match self.word(paint, &["gold", "red", "blue", "mint", "white"])? {
                        "gold" => "#FFCB49",
                        "red" => "#FF6051",
                        "blue" => "#52C6FF",
                        "mint" => "#6FF1C2",
                        _ => "#FFFFFF",
                    };
                    shot.subjects.push(Subject::Shape(
                        color,
                        self.word(shape, &["star", "diamond", "hexagon", "triangle"])?,
                    ))
                }
                _ => bail!("try Zoom in, Weather snow or Show gold star"),
            }
        }
        ensure!(
            shot.subjects.len() <= 1
                || !shot
                    .subjects
                    .iter()
                    .any(|s| matches!(s, Subject::Actor(_, "door" | "chair" | "table"))),
            "use one subject for an indoor walk"
        );
        ensure!(
            shot.furniture.is_empty() || shot.subjects.is_empty(),
            "use named destinations for all actors in a custom room"
        );
        ensure!(
            if shot.group.is_empty() {
                shot.checking_recipe || shot.performances.is_empty() || shot.subjects.len() == 2
            } else {
                shot.subjects.len() == shot.group.len()
            },
            "use a single acting pair per scene"
        );
        ensure!(shot.subjects.len() <= 4, "maximum four subjects per scene");
        Ok(())
    }
}

enum Subject {
    Actor(String, &'static str),
    Shape(&'static str, &'static str),
}
#[derive(Default)]
struct Shot {
    place: &'static str,
    time: &'static str,
    duration: Option<f64>,
    title: Option<String>,
    subtitle: Option<String>,
    blocking: Vec<Value>,
    landmarks: BTreeMap<String, u8>,
    group: Vec<String>,
    checking_recipe: bool,
    performances: Vec<Value>,
    shots: Vec<Value>,
    automatic: bool,
    zoom: Option<&'static str>,
    weather: Option<&'static str>,
    link: continuity::Link,
    furniture: Vec<layout::Item>,
    subjects: Vec<Subject>,
}

fn ensure_actor(cast: &mut Vec<Value>, id: &str) {
    if !cast.iter().any(|c| c["id"] == id) {
        let style = cast.len() % 4;
        let hair = ["bun", "curls", "bob", "crop"][style];
        let outfit = ["jacket", "hoodie", "tee", "jacket"][style];
        let shirt = ["#E35742", "#178E9C", "#E7AB37", "#5764BC"][style];
        cast.push(json!({"id":id,"human":{"hair":hair,"outfit":outfit,"shirt":shirt}}));
    }
}
impl Shot {
    fn movement(&mut self, at: u64, cmd: &str, words: &[&str]) -> Result<bool> {
        let mut kind = cmd.to_ascii_lowercase();
        let verb = words
            .first()
            .copied()
            .unwrap_or_default()
            .to_ascii_lowercase();
        let (actor, args) = match kind.as_str() {
            "walk" | "formation" => (None, words),
            "enter" | "exit" => {
                let (actor, args) = words.split_first().context("use Enter Mira left for 2s")?;
                (Some(name(Some(actor), "", 0)?), args)
            }
            _ if matches!(
                verb.as_str(),
                "moves"
                    | "approaches"
                    | "crosses"
                    | "departs"
                    | "runs"
                    | "curves"
                    | "stops"
                    | "follows"
            ) && !matches!(kind.as_str(), "title" | "subtitle") =>
            {
                let mut args = &words[1..];
                if matches!(verb.as_str(), "moves" | "runs" | "curves") {
                    ensure!(
                        args.first().is_some_and(|s| s.eq_ignore_ascii_case("to")),
                        "use Mira moves to 70% for 3s"
                    );
                    args = &args[1..];
                }
                kind = verb;
                (Some(name(Some(cmd), "", 0)?), args)
            }
            _ => return Ok(false),
        };
        let stop;
        let args = if kind == "stops" {
            let [word, duration] = args else {
                bail!("use Mira stops for 1s")
            };
            stop = ["here", *word, *duration];
            &stop[..]
        } else {
            args
        };
        let [value, for_word, duration] = args else {
            bail!("use Walk right for 3s or Formation close for 2s")
        };
        ensure!(
            for_word.eq_ignore_ascii_case("for"),
            "use for before the movement length"
        );
        let duration = ms(duration
            .strip_suffix(['s', 'S'])
            .context("use seconds like 2s")?
            .parse()?)?;
        let value = if matches!(kind.as_str(), "approaches" | "crosses" | "follows") {
            name(Some(value), "", 0)?
        } else {
            value.to_ascii_lowercase()
        };
        if matches!(kind.as_str(), "moves" | "curves" | "runs") {
            blocking::percent(&value)?;
        }
        let mut cue = json!({"kind":kind,"at":at as f64/1000.,"duration":duration as f64/1000.,"value":value});
        if let Some(id) = actor {
            cue["actor"] = json!(id);
        }
        self.blocking.push(cue);
        Ok(true)
    }
    fn perform(&mut self, at: Option<u64>, actor: &str, words: &[&str]) -> Result<bool> {
        let [verb, partner, tail @ ..] = words else {
            return Ok(false);
        };
        if ["title", "subtitle", "show", "camera"]
            .iter()
            .any(|cmd| actor.eq_ignore_ascii_case(cmd))
        {
            return Ok(false);
        }
        let action = verb.to_ascii_lowercase();
        if !performance::VERBS.contains(&action.as_str()) {
            return Ok(false);
        }
        let actor = name(Some(actor), "", 0)?;
        let spoken = partner.ends_with(':');
        ensure!(spoken != tail.is_empty(), "use Mira asks Kai: Ready?");
        let partner = name(Some(partner.trim_end_matches(':')), "", 0)?;
        ensure!(
            actor != partner,
            "a performance requires two different people"
        );
        let partner = if !self.group.is_empty() && partner.eq_ignore_ascii_case("everyone") {
            "everyone".to_string()
        } else {
            partner
        };
        if !self.group.is_empty() {
            ensure!(
                self.group.contains(&actor)
                    && (partner == "everyone" || self.group.contains(&partner)),
                "use names declared in Group or address everyone"
            );
        } else if !self.checking_recipe {
            for id in [&actor, &partner] {
                if !self
                    .subjects
                    .iter()
                    .any(|s| matches!(s,Subject::Actor(a,"perform") if a==id))
                {
                    self.subjects.push(Subject::Actor(id.clone(), "perform"));
                }
            }
            ensure!(
                self.subjects.len() == 2,
                "use a single acting pair per scene"
            );
        }
        let mut cue = json!({"actor":actor,"partner":partner,"action":action});
        if spoken {
            let text = tail.join(" ");
            ensure!(
                text.chars().count() <= 150,
                "use up to 150 characters per line"
            );
            cue["text"] = json!(text);
        }
        if !spoken || at.is_some() {
            cue["at"] = json!(at.unwrap_or(0) as f64 / 1000.);
        }
        self.performances.push(cue);
        Ok(true)
    }
    fn camera(&mut self, at: u64, words: &[&str]) -> Result<()> {
        ensure!(
            !self.automatic && self.zoom.is_none(),
            "choose one camera mode"
        );
        let at = at as f64 / 1000.;
        let cue = match words {
            [mode] if mode.eq_ignore_ascii_case("auto") => {
                ensure!(
                    at == 0. && self.shots.is_empty(),
                    "Camera auto must be the only camera direction"
                );
                self.automatic = true;
                return Ok(());
            }
            [mode] if mode.eq_ignore_ascii_case("group") => json!({"at":at,"view":"group"}),
            [mode] if mode.eq_ignore_ascii_case("wide") => json!({"at":at,"view":"wide"}),
            [mode, target]
                if matches!(
                    mode.to_ascii_lowercase().as_str(),
                    "follow" | "close" | "detail"
                ) =>
            {
                json!({"at":at,"view":mode.to_ascii_lowercase(),"target":name(Some(target),"",0)?})
            }
            _ => bail!("use Camera auto, wide, follow Mira, close Mira or detail beacon"),
        };
        self.shots.push(cue);
        Ok(())
    }
    fn emit(
        self,
        index: usize,
        [w, h]: [f64; 2],
        cast: &mut Vec<Value>,
        envs: &mut Vec<Value>,
    ) -> Value {
        let chars = self
            .title
            .iter()
            .chain(&self.subtitle)
            .map(|s| s.chars().count())
            .sum::<usize>();
        let walking = self.furniture.iter().any(|f| f.actor.is_some())
            || self.subjects.iter().any(|s| {
                matches!(
                    s,
                    Subject::Actor(_, "left" | "right" | "door" | "chair" | "table")
                )
            });
        let seconds = self
            .duration
            .unwrap_or_else(|| (1.4 + chars as f64 * 0.065).max(if walking { 3.6 } else { 2.5 }));
        let seconds = if self.duration.is_none() {
            self.performances.iter().fold(seconds, |d, c| {
                d.max(c["at"].as_f64().unwrap_or_default() + 1.6)
            })
        } else {
            seconds
        };
        let seconds = if self.duration.is_none() {
            self.blocking.iter().fold(seconds, |d, c| {
                d.max(c["at"].as_f64().unwrap() + c["duration"].as_f64().unwrap())
            })
        } else {
            seconds
        };
        let env = format!("setting_{}_{}", self.place, self.time);
        if !envs.iter().any(|v| v["id"] == env) {
            envs.push(json!({"id":env,"landscape":self.place,"time":self.time,"seed":17}));
        }
        let mut scene = json!({"id":format!("scene{index}"),"environment":env,"duration":seconds});
        if index > 1 {
            scene["transition"] = json!("dissolve");
            scene["transitionDuration"] = json!(0.32);
        }
        if let Some(weather) = self.weather {
            scene["weather"] = json!(weather)
        }
        let moving = !self.blocking.is_empty();
        if moving {
            scene["blocking"] = json!(self.blocking);
        }
        if !self.performances.is_empty() {
            if self.duration.is_none() && self.performances.iter().any(|c| c.get("text").is_some())
            {
                scene["fitDialogue"] = json!(true);
            }
            scene["performances"] = json!(self.performances);
            if !self.group.is_empty() {
                scene["actingGroup"] = json!(self.group);
            }
        }
        if self.automatic {
            scene["camera"] = json!({"shots":"auto"});
        }
        if !self.shots.is_empty() {
            scene["camera"] = json!({"shots":self.shots});
        }
        if let Some(zoom) = self.zoom {
            let (a, b) = if zoom == "in" { (1., 1.12) } else { (1.12, 1.) };
            scene["camera"] = json!({"zoom":a,"keys":[{"at":seconds,"zoom":b}]});
        }
        let mut layers = vec![];
        if !self.furniture.is_empty() {
            scene["customFurniture"] = json!(true);
            layers = layout::emit(self.furniture, w, h, cast);
        }
        for (id, percent) in self.landmarks {
            let unit = (h / 810.).min(w / 1100.);
            layers.push(json!({"kind":"prop","prop":id,"id":format!("object_{id}"),"size":[80.*unit,64.*unit],"center":[w*f64::from(percent)/100.,h*0.81-32.*unit]}));
        }
        let lane = w * if moving { 0.62 } else { 0.88 } / self.subjects.len().max(1) as f64;
        for (i, subject) in self.subjects.into_iter().enumerate() {
            let x = w * if moving { 0.19 } else { 0.06 } + lane * (i as f64 + 0.5);
            let y = h * 0.615;
            match subject {
                Subject::Actor(id, act) => {
                    ensure_actor(cast, &id);
                    if matches!(act, "door" | "chair" | "table") {
                        let scale = (h / 740.).min(w / 900.);
                        let (start, target) = match act {
                            "door" => (0.32, "roomDoor"),
                            "chair" => (0.74, "roomSeat"),
                            _ => (0.71, "roomTable"),
                        };
                        layers.push(json!({"id":format!("subject{i}"),"kind":"character","character":id,"scale":scale,"center":[start*w,h*0.83-190.*scale],"goTo":target}));
                        continue;
                    }
                    let scale = (h / 810.).min(
                        lane / if moving {
                            370.
                        } else if self.group.is_empty() {
                            490.
                        } else {
                            400.
                        },
                    );
                    let floor = y + scale * 211.;
                    let mut shadow = json!({"kind":"ellipse","center":[x,floor],"size":[scale*226.,scale*24.],"color":"#0F0B25","opacity":0.42});
                    let mut actor = json!({"id":format!("subject{i}"),"kind":"character","character":id,"expression":"happy","scale":scale,"natural":true});
                    actor["center"] = json!([x, y]);
                    match act {
                        "left" | "right" => {
                            let dx = lane * if act == "right" { 0.19 } else { -0.19 };
                            actor.as_object_mut().unwrap().remove("center");
                            actor["walkPath"] = json!([[x - dx, y], [x + dx, y]]);
                            actor["head"] = json!(act);
                            shadow["center"] = json!([x - dx, floor]);
                            shadow["keys"] =
                                json!([{"at":seconds,"center":[x+dx,floor],"ease":"linear"}]);
                        }
                        "perform" => {
                            if moving {
                                shadow["id"] = json!(format!("subject{i}Shadow"));
                            }
                            actor["expression"] = json!("neutral");
                            actor["facial"] = json!({"blend":0.18});
                        }
                        "bows" | "cheers" => actor["pose"] = json!(act.trim_end_matches('s')),
                        _ => actor["action"] = json!(act.trim_end_matches('s')),
                    }
                    layers.push(shadow);
                    layers.push(actor);
                }
                Subject::Shape(color, kind) => {
                    let size = (h * 0.32).min(lane * 0.62);
                    layers.push(json!({"kind":kind,"center":[x,y],"size":[size,size],"color":color,"preset":"float","shadow":true}));
                }
            }
        }
        let both = self.title.is_some() && self.subtitle.is_some();
        if chars > 0 {
            let panel_height = h * if both { 0.245 } else { 0.17 };
            let width = (h * (chars as f64 * 0.064 + 0.19)).clamp(w * 0.34, w * 0.86);
            layers.push(json!({"kind":"rect","fixed":true,"size":[width,panel_height],"center":[w/2.,h*0.18],"color":"#10182F","opacity":0.83}));
            layers.push(json!({"kind":"rect","fixed":true,"size":[w*0.09,h*0.005],"center":[w/2.,h*0.18+panel_height/2.],"color":"#F9C777"}));
        }
        for (big, label) in [(true, self.title), (false, self.subtitle)] {
            if let Some(text) = label {
                let y = if !both {
                    0.18
                } else if big {
                    0.145
                } else {
                    0.237
                };
                let font = (h * if big { 0.09 } else { 0.044 })
                    .min(w * 0.76 / text.chars().count() as f64);
                layers.push(json!({"kind":"text","fixed":true,"center":[w/2.,h*y],"text":text,"font":font,"color":if big{"#FFF4CF"}else{"#91E9DF"},"typography":{"bold":big,"reveal":"rise","seconds":0.48}}));
            }
        }
        scene["layers"] = json!(layers);
        scene
    }
}

pub(super) fn plan(
    input: &str,
    lines: &str,
    recipes: BTreeMap<String, String>,
    devices: &Devices,
    size: [u32; 2],
) -> Result<Plan> {
    let script = is_cast(lines);
    let prose = lines
        .split_whitespace()
        .next()
        .is_some_and(|w| w.eq_ignore_ascii_case("in"));
    if prose || script {
        ensure!(devices.is_empty(), "devices require Scene directions");
        ensure!(recipes.is_empty(), "recipes require Scene directions");
    }
    ensure!(recipes.len() <= 32, "maximum 32 recipes");
    for (id, body) in &recipes {
        name(Some(id), "", 0)?;
        ensure!(
            !body.trim().is_empty() && body.len() <= 4096,
            "recipe {id} needs 1–4096 bytes"
        );
        let mut check = Reader::default();
        let mut sample = Shot {
            place: "library",
            checking_recipe: true,
            ..Default::default()
        };
        for (j, line) in body.lines().map(str::trim).enumerate() {
            if line.is_empty() {
                continue;
            }
            ensure!(
                line.len() <= 512,
                "recipe {id} line {} exceeds 512 bytes",
                j + 1
            );
            let cmd = line.split_whitespace().next().unwrap();
            ensure!(
                !cmd.eq_ignore_ascii_case("use") && !cmd.eq_ignore_ascii_case("scene"),
                "recipe {id} cannot contain Use or Scene"
            );
            check
                .cue(&mut sample, line)
                .with_context(|| format!("recipe {id} line {}", j + 1))?;
        }
    }
    let mut reader = Reader::default();
    let mut shots: Vec<Shot> = vec![];
    if !prose && !script {
        for (i, line) in lines.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            reader.at = format!("directions line {}", i + 1);
            let at = reader.at.clone();
            ensure!(line.len() <= 512, "{at}: maximum 512 bytes");
            let words: Vec<_> = line.split_whitespace().collect();
            if words[0].eq_ignore_ascii_case("continue") {
                ensure!(shots.len() < 100, "maximum 100 scenes");
                let prev = shots.last().context("Continue needs a previous Scene")?;
                ensure!(
                    !prev.furniture.is_empty(),
                    "Continue requires named furniture"
                );
                let mut args = vec![prev.place];
                args.extend_from_slice(&words[1..]);
                let mut next = reader.header(&args).context(at)?;
                if !words.get(1).is_some_and(|w| w.eq_ignore_ascii_case("at")) {
                    next.time = prev.time;
                }
                next.furniture = prev.furniture.clone();
                for item in &mut next.furniture {
                    item.actor = None;
                }
                next.link.keep = true;
                shots.push(next);
                continue;
            }
            if words[0].eq_ignore_ascii_case("scene") {
                ensure!(shots.len() < 100, "maximum 100 scenes");
                shots.push(reader.header(&words[1..]).context(at)?);
                continue;
            }
            let shot = shots
                .last_mut()
                .with_context(|| format!("{at}: start with Scene forest at sunset"))?;
            if words[0].eq_ignore_ascii_case("use") {
                ensure!(words.len() == 2, "{at}: expected Use recipeName");
                let body = recipes
                    .get(words[1])
                    .with_context(|| format!("{at}: unknown recipe {}", words[1]))?;
                for (j, cue) in body.lines().enumerate() {
                    if cue.trim().is_empty() {
                        continue;
                    }
                    reader.at = format!("{at}, recipe {} line {}", words[1], j + 1);
                    reader.cue(shot, cue.trim()).context(reader.at.clone())?;
                }
            } else {
                reader.cue(shot, line).context(at)?;
            }
        }
        ensure!(!shots.is_empty(), "directions need a Scene");
    }
    let mut output: Value = serde_json::from_str(input)?;
    let obj = output.as_object_mut().unwrap();
    obj.remove("directions");
    obj.remove("recipes");
    let mut objects: BTreeMap<String, String> =
        serde_json::from_value(obj.remove("objects").unwrap_or(json!({})))?;
    ensure!(
        objects.len() <= 64 && (objects.is_empty() || !(script || prose)),
        "use up to 64 objects in Scene directions"
    );
    let stock = ["book", "cup", "gift"];
    let art: BTreeSet<_> = obj
        .get("art")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|a| a["id"].as_str())
        .collect();
    let mut types = BTreeMap::new();
    for (id, device) in devices {
        ensure!(
            !art.contains(id.as_str()) && !objects.contains_key(id),
            "device name {id} conflicts with artwork or object"
        );
        types.insert(id.clone(), device);
    }
    for (id, source) in &objects {
        if let Some(device) = devices.get(source) {
            types.insert(id.clone(), device);
        }
        name(Some(id), "", 0)?;
        ensure!(
            id.len() <= 57 && !stock.contains(&id.to_ascii_lowercase().as_str()),
            "reserved or oversized object name {id}"
        );
        ensure!(
            devices.contains_key(source)
                || stock.contains(&source.as_str())
                || matches!(source.as_str(), "key" | "box" | "apple")
                || art.contains(source.as_str()),
            "unknown object artwork {source}"
        );
    }
    for source in objects.values_mut() {
        if matches!(source.as_str(), "key" | "apple" | "box") && art.contains(source.as_str()) {
            *source = format!("@{source}");
        }
    }
    for id in art {
        if !stock.contains(&id.to_ascii_lowercase().as_str()) && id.len() <= 57 {
            objects.entry(id.into()).or_insert_with(|| format!("@{id}"));
        }
    }
    for (id, device) in &types {
        objects.insert(
            id.clone(),
            format!("@{}", device.states[&device.initial].art),
        );
    }
    let catalog = devices::Catalog { objects, types };
    catalog.validate()?;
    let mut cast: Vec<Value> =
        serde_json::from_value(obj.remove("characters").unwrap_or(json!([])))?;
    let mut envs: Vec<Value> = vec![];
    let mut notes = vec![];
    let mut scenes: Vec<_> = if script {
        cast::expand(lines, size, &mut reader, &mut envs, &mut notes)?
    } else if prose {
        narrative::expand(
            lines,
            size.map(f64::from),
            &mut reader,
            &mut cast,
            &mut envs,
            &mut notes,
        )?
    } else {
        let mut state = continuity::Room::default();
        let mut output = Vec::new();
        for (i, mut shot) in shots.into_iter().enumerate() {
            ensure!(
                shot.group.is_empty()
                    || (!shot.performances.is_empty() && shot.furniture.is_empty()),
                "Group needs a performance and no named furniture"
            );
            ensure!(
                shot.landmarks.is_empty() || shot.furniture.is_empty(),
                "Prop cannot be combined with custom furniture or Continue"
            );
            let link = std::mem::take(&mut shot.link);
            let mut scene = shot.emit(i + 1, size.map(f64::from), &mut cast, &mut envs);
            state
                .connect(&mut scene, link, size.map(f64::from), &catalog)
                .with_context(|| format!("scene {} continuity", i + 1))?;
            output.push(scene);
        }
        output
    };
    if let Some(raw) = obj.remove("voices") {
        ensure!(!prose, "voices requires Cast or paired dialogue");
        let mut queues: BTreeMap<String, std::collections::VecDeque<String>> =
            serde_json::from_value(raw)?;
        ensure!(
            !queues.is_empty() && queues.values().all(|v| !v.is_empty()),
            "supply at least one clip per voice"
        );
        for scene in &mut scenes {
            let (cues, key) = if script {
                (
                    scene["sequence"]["actions"]
                        .as_array_mut()
                        .context("missing actions")?,
                    "speaker",
                )
            } else {
                let Some(cues) = scene.get_mut("performances").and_then(Value::as_array_mut) else {
                    continue;
                };
                (cues, "actor")
            };
            for cue in cues {
                if (script || cue.get("text").is_some())
                    && let Some(speaker) = cue[key].as_str()
                    && let Some(queue) = queues.get_mut(speaker)
                {
                    let clip = queue
                        .pop_front()
                        .with_context(|| format!("missing voice clip for {speaker}"))?;
                    cue["voice"] = json!(clip);
                }
            }
        }
        for (speaker, queue) in queues {
            ensure!(queue.is_empty(), "unused voice clip for {speaker}");
        }
    }
    let mut settings: Vec<Value> =
        serde_json::from_value(obj.remove("environments").unwrap_or(json!([])))?;
    settings.extend(envs);
    obj.insert("environments".into(), json!(settings));
    obj.insert("characters".into(), json!(cast));
    obj.insert("scenes".into(), json!(scenes));
    let storyboard = serde_json::to_string_pretty(&output)?;
    ensure!(
        storyboard.len() <= 1024 * 1024,
        "expanded storyboard exceeds 1 MiB"
    );
    Ok(Plan {
        storyboard,
        corrections: reader.corrections,
        shots: notes,
    })
}
