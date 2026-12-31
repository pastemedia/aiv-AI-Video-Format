//! Optional close-up rig. Pupils, lids and speech run on independent tracks.
use super::*;

#[derive(Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(in crate::story) struct Features {
    iris: Option<String>,
    brows: Option<String>,
    lips: Option<String>,
    freckles: bool,
}
impl Features {
    pub(super) fn resolve(&mut self, p: illustration::Palette) {
        for c in [&mut self.iris, &mut self.brows, &mut self.lips]
            .into_iter()
            .flatten()
        {
            p.resolve(c);
        }
    }
    pub(super) fn validate(&self) -> Result<()> {
        for c in [&self.iris, &self.brows, &self.lips].into_iter().flatten() {
            color(c)?;
        }
        Ok(())
    }
}
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Brows {
    Relaxed,
    Raised,
    Knitted,
    Worried,
    Arched,
}
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Mouth {
    Rest,
    Smile,
    Grin,
    Frown,
    Round,
    Open,
    Bite,
    Tongue,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::story) struct Preset {
    id: String,
    mood: String,
    brows: Option<Brows>,
    mouth: Option<Mouth>,
}
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Look {
    at: f64,
    x: f64,
    y: f64,
}
#[derive(Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(in crate::story) struct Controls {
    brows: Option<Brows>,
    mouth: Option<Mouth>,
    blend: Option<f64>,
    blinks: Option<Vec<f64>>,
    gaze: Vec<Look>,
}
impl Controls {
    pub(in crate::story) fn glance(&mut self, start: u64, end: u64, x: f64, y: f64) {
        if let Some(previous) = self.gaze.last() {
            self.gaze.push(Look {
                at: seconds(start),
                ..previous.clone()
            });
        }
        self.gaze.push(Look {
            at: seconds(start + ((end - start) / 4).min(180)),
            x,
            y,
        });
    }
}
pub(in crate::story) fn validate(presets: &[Preset]) -> Result<()> {
    ensure!(presets.len() <= 64, "maximum 64 face presets");
    let mut ids = BTreeSet::new();
    for p in presets {
        ensure!(
            ids.insert(name(Some(&p.id), "", 0)?),
            "duplicate face preset {}",
            p.id
        );
        ensure!(
            FACES.contains(&p.mood.as_str()),
            "unknown face preset mood {}",
            p.mood
        );
    }
    Ok(())
}
pub(super) fn enabled(l: &Layer) -> bool {
    l.profile != 0
        || l.facial.is_some()
        || l.features.is_some()
        || l.expression
            .iter()
            .chain(l.expressions.iter().map(|e| &e.name))
            .any(|s| s.starts_with("preset:"))
}
fn image(
    id: &str,
    parent: Option<&str>,
    body: String,
    human: bool,
    art: &mut human::Artwork,
) -> Layer {
    let height = if human { 120 } else { 80 };
    let svg =
        format!("<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 160 {height}'>{body}</svg>");
    Layer {
        kind: "image".into(),
        id: Some(id.into()),
        parent: parent.map(str::to_owned),
        center: Some([0., if human { 20. } else { 0. }]),
        size: Some([160., height as f64]),
        asset: Some(human::save(svg, art)),
        ..Default::default()
    }
}
fn pupils(l: &Layer, c: &Controls, duration: u64) -> Result<Layer> {
    let mut layer = group();
    layer.id = Some("gaze".into());
    layer.parent = Some("lids".into());
    ensure!(c.gaze.len() <= 128, "maximum 128 gaze cues");
    ensure!(
        c.gaze.is_empty() || l.drive.gaze.is_empty(),
        "choose facial gaze or lookAt"
    );
    let mut previous = None;
    for cue in &c.gaze {
        let t = ms(cue.at)?;
        ensure!(
            t <= duration && previous.is_none_or(|p| t > p),
            "gaze times must increase within visible time"
        );
        ensure!(
            cue.x.abs() <= 1. && cue.y.abs() <= 1.,
            "gaze x and y must be -1 to 1"
        );
        let p = [5. * cue.x, 3. * cue.y];
        if t == 0 {
            layer.center = Some(p);
        } else {
            layer.keys.push(Key {
                at: seconds(t),
                center: Some(p),
                ..Default::default()
            });
        }
        previous = Some(t);
    }
    for (i, [x, y]) in l.drive.gaze.iter().enumerate() {
        let p = [x * 5. / 11., y * 3. / 7.];
        if i == 0 {
            layer.center = Some(p);
        } else {
            layer.keys.push(Key {
                at: seconds(duration) * i as f64 / (l.drive.gaze.len() - 1) as f64,
                center: Some(p),
                ease: Some("linear".into()),
                ..Default::default()
            });
        }
    }
    Ok(layer)
}
fn blink(c: &Controls, duration: u64, closed: &mut Layer) -> Result<Layer> {
    let mut eyes = group();
    eyes.id = Some("lids".into());
    closed.opacity = Some(0.);
    let times = if let Some(times) = &c.blinks {
        ensure!(times.len() <= 32, "maximum 32 blinks");
        times.iter().copied().map(ms).collect::<Result<Vec<_>>>()?
    } else {
        (1860..duration.saturating_sub(90))
            .step_by(3400)
            .take(32)
            .collect()
    };
    let mut previous = 0;
    for t in times {
        ensure!(
            t > previous + 70 && t + 90 <= duration,
            "blinks need 70ms before and 90ms after without overlap"
        );
        for (time, open) in [(t - 70, 1.), (t, 0.), (t + 30, 0.), (t + 90, 1.)] {
            for (layer, opacity) in [(&mut eyes, open), (&mut *closed, 1. - open)] {
                layer.keys.push(Key {
                    at: seconds(time),
                    opacity: Some(opacity),
                    ..Default::default()
                });
            }
        }
        previous = t + 90;
    }
    Ok(eyes)
}
fn mouth(shape: Mouth, ink: &str) -> String {
    let detail = match shape {
        Mouth::Rest => "<path d='M68 58H92'/>",
        Mouth::Smile => "<path d='M62 54Q80 72 98 54'/>",
        Mouth::Frown => "<path d='M65 64Q80 49 95 64'/>",
        Mouth::Round => "<ellipse cx='80' cy='59' rx='8' ry='10' fill='#4A2033'/>",
        Mouth::Bite => {
            "<rect x='64' y='52' width='32' height='14' rx='7' fill='#FFF9E7'/><path d='M67 59H93' stroke-width='2'/>"
        }
        Mouth::Open => {
            "<ellipse cx='80' cy='59' rx='15' ry='11' fill='#482035'/><path d='M70 64Q80 57 90 64Q80 73 70 64Z' fill='#FF8993' stroke='none'/>"
        }
        Mouth::Grin => {
            "<path d='M59 51Q80 55 101 51Q80 87 59 51Z' fill='#512033'/><path d='M63 53Q80 56 97 53L92 59H68Z' fill='#FFFAED' stroke='none'/><path d='M72 65Q80 60 88 65Q80 70 72 65Z' fill='#FB8191' stroke='none'/>"
        }
        Mouth::Tongue => {
            "<path d='M61 53H99Q80 80 61 53Z' fill='#57273B'/><path d='M72 60H88V66Q80 78 72 66Z' stroke='none' fill='#F97686'/>"
        }
    };
    format!("<g fill='none' stroke='{ink}' stroke-width='4' stroke-linecap='round'>{detail}</g>")
}
fn eyes(mood: &str, iris: &str, profile: i8) -> (String, String) {
    let mut sockets = String::new();
    let mut pupils = String::new();
    for x in [42, 118] {
        if (profile == 1 && x == 118) || (profile == -1 && x == 42) {
            continue;
        }
        if matches!(mood, "blink" | "laugh" | "sleepy") || mood == "wink" && x == 118 {
            let y = if mood == "sleepy" { 45 } else { 23 };
            write!(sockets,"<path transform='translate({x} 0)' d='M-14 35Q0 {y} 14 35' stroke='#392339' stroke-width='5' stroke-linecap='round' fill='none'/>").unwrap();
        } else {
            let r = if mood == "surprised" { 18 } else { 14 };
            write!(sockets,"<ellipse cx='{x}' cy='33' rx='17' ry='{r}' fill='#FFFBF0' stroke='#392339' stroke-width='2'/>").unwrap();
            write!(pupils,"<g transform='translate({x} 33)'><circle r='10' fill='{iris}'/><circle r='5.5' fill='#201C31'/><circle cx='-3' cy='-4' r='3' fill='white'/><circle cx='4' cy='3' r='1.4' fill='white'/></g>").unwrap();
        }
    }
    (sockets, pupils)
}
fn brows(shape: Brows, ink: &str, profile: i8) -> String {
    let (left, right) = match shape {
        Brows::Relaxed => ("M26 13Q40 7 57 12", "M103 12Q120 7 134 13"),
        Brows::Raised => ("M25 9Q40 -3 57 7", "M103 7Q120 -3 135 9"),
        Brows::Knitted => ("M25 7L57 17", "M103 17L135 7"),
        Brows::Worried => ("M25 16Q44 14 57 5", "M103 5Q116 14 135 16"),
        Brows::Arched => ("M25 10Q40 -4 57 8", "M103 14L135 11"),
    };
    let left = if profile == -1 { "" } else { left };
    let right = if profile == 1 { "" } else { right };
    format!(
        "<path d='{left}{right}' stroke='{ink}' stroke-width='5' stroke-linecap='round' fill='none'/>"
    )
}

pub(super) fn draw(
    l: &Layer,
    duration: u64,
    presets: &[Preset],
    art: &mut human::Artwork,
) -> Result<Vec<Layer>> {
    let c = l.facial.clone().unwrap_or_default();
    let f = l.features.clone().unwrap_or_default();
    let human = l.human_face;
    let eye_y = if human { 11 } else { 0 };
    let lip_y = if human { 32 } else { 0 };
    let eye = |s: String| format!("<g transform='translate(0 {eye_y})'>{s}</g>");
    let ink = f.brows.as_deref().unwrap_or("#372135");
    let lip = f.lips.as_deref().unwrap_or("#52223B");
    let mut closed = Layer::default();
    let mut result = vec![blink(&c, duration, &mut closed)?, pupils(l, &c, duration)?];
    if !closed.keys.is_empty() {
        let mut arc = image(
            "blink",
            None,
            eye(eyes("blink", "", l.profile).0),
            human,
            art,
        );
        arc.opacity = closed.opacity;
        arc.keys = closed.keys;
        result.push(arc);
    }
    if f.freckles && l.profile == 0 {
        result.push(image("freckles",None,eye("<g fill='#92482D' opacity='.69'><circle cx='23' cy='53' r='2'/><circle cx='30' cy='57' r='2'/><circle cx='37' cy='52' r='2'/><circle cx='137' cy='53' r='2'/><circle cx='130' cy='57' r='2'/><circle cx='123' cy='52' r='2'/></g>".into()),human,art));
    }
    let speaking = !l.drive.mouth.is_empty() || !l.drive.speech.is_empty();
    if speaking {
        let mut speech = Vec::new();
        robot::speech(l, &mut speech);
        for part in &mut speech {
            if human {
                part.center = Some([0., 39.]);
            }
            if let Some(svg) = part.asset.as_deref().and_then(robot::asset) {
                part.asset = Some(human::save(svg.replace("#86FFE2", lip), art));
            } else {
                part.color = Some(lip.into());
            }
        }
        result.extend(speech);
    }
    ensure!(l.expressions.len() <= 128, "maximum 128 expression changes");
    let blend = c.blend.unwrap_or(0.16);
    ensure!(
        (0.0..=1.).contains(&blend),
        "facial blend must be 0 to 1 second"
    );
    let mut start = 0;
    let mut incoming = 0;
    let mut name = l.expression.as_deref().unwrap_or("happy");
    for i in 0..=l.expressions.len() {
        let next = l.expressions.get(i);
        let end = next.map(|e| ms(e.at)).transpose()?.unwrap_or(duration);
        ensure!(
            end > start && end <= duration,
            "expression changes must increase inside visible time"
        );
        let preset = name
            .strip_prefix("preset:")
            .map(|id| {
                presets
                    .iter()
                    .find(|p| p.id == id)
                    .with_context(|| format!("unknown face preset {id}"))
            })
            .transpose()?;
        let mood = preset.map_or(name, |p| p.mood.as_str());
        ensure!(
            FACES.contains(&mood),
            "facial controls require built-in expressions or preset:id, got {mood}"
        );
        let brow = c
            .brows
            .or_else(|| preset.and_then(|p| p.brows))
            .unwrap_or(match mood {
                "sad" | "sleepy" => Brows::Worried,
                "angry" => Brows::Knitted,
                "surprised" | "laugh" => Brows::Raised,
                "curious" | "wink" => Brows::Arched,
                _ => Brows::Relaxed,
            });
        let lips = c
            .mouth
            .or_else(|| preset.and_then(|p| p.mouth))
            .unwrap_or(match mood {
                "angry" | "sad" => Mouth::Frown,
                "surprised" => Mouth::Round,
                "laugh" => Mouth::Grin,
                "talk" => Mouth::Open,
                "happy" | "wink" | "blink" => Mouth::Smile,
                _ => Mouth::Rest,
            });
        // Cap each dissolve at the next cue, including closely spaced reactions.
        let after = l
            .expressions
            .get(i + 1)
            .map(|e| ms(e.at))
            .transpose()?
            .unwrap_or(duration);
        let outgoing = ms(blend)?.min(after.saturating_sub(end));
        let mut add = |id: &str, parent: Option<&str>, body: String| {
            let mut p = image(&format!("{id}{}", i + 1), parent, body, human, art);
            // Switch sockets and pupils atomically. Compositing two fading
            // eye whites over moving pupils washes out the iris.
            if matches!(id, "sockets" | "pupils") {
                p.start = Some(seconds(start + incoming / 2));
                p.end = Some(seconds(end + outgoing / 2));
            } else {
                p.start = Some(seconds(start));
                p.end = Some(seconds(end + outgoing));
                p.fade = Some([seconds(incoming), seconds(outgoing)]);
            }
            result.push(p);
        };
        let (sockets, iris) = eyes(mood, f.iris.as_deref().unwrap_or("#39766E"), l.profile);
        add("sockets", Some("lids"), eye(sockets));
        if !iris.is_empty() {
            add("pupils", Some("gaze"), eye(iris));
        }
        add("brows", None, eye(brows(brow, ink, l.profile)));
        if !speaking || !l.drive.turns.is_empty() {
            add(
                "lips",
                None,
                format!(
                    "<g transform='translate(0 {lip_y})'>{}</g>",
                    mouth(lips, lip)
                ),
            );
            // Each turn starts a new expression. Clip the expression mouth
            // to listening time, including the transition into the next line.
            if !l.drive.turns.is_empty() {
                let mut lips = result.pop().unwrap();
                let mut from = start;
                let mut until = end + outgoing;
                for &(a, b) in &l.drive.turns {
                    if a <= start {
                        from = from.max(b);
                    } else {
                        until = until.min(a);
                    }
                }
                if from < until {
                    lips.start = Some(seconds(from));
                    lips.end = Some(seconds(until));
                    lips.fade = Some([
                        if from == start { seconds(incoming) } else { 0. },
                        if until > end {
                            seconds(outgoing.min(until - from))
                        } else {
                            0.
                        },
                    ]);
                    result.push(lips);
                }
            }
        }
        incoming = outgoing;
        start = end;
        if let Some(next) = next {
            name = &next.name;
        }
    }
    Ok(result)
}
