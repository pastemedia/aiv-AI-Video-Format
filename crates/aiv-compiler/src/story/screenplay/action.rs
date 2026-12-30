//! Stage action inserts in local rig coordinates. Only ordinary layers and grips survive.
use super::*;
type Point = [f64; 2];

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Vehicle {
    Car,
    Truck,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Location {
    Hand(usize, bool),
    Stand(usize, bool),
}

fn shape(id: &str, kind: &str, center: Point, size: Point, color: &str) -> Layer {
    Layer {
        id: Some(id.into()),
        kind: kind.into(),
        center: Some(center),
        size: Some(size),
        color: Some(color.into()),
        ..Default::default()
    }
}

fn prop(name: &str, p: Point, s: f64) -> Layer {
    let id = format!("prop_{name}");
    let mut l = shape(&id, "rect", p, [64. * s; 2], "#FFCB48");
    match name {
        "star" => {
            l.kind = "star".into();
            l.gradient = Some("#FF842A".into())
        }
        "ball" => {
            l.kind = "ellipse".into();
            l.gradient = Some("#DB384A".into())
        }
        _ => {
            l.kind = "image".into();
            l.color = None;
            l.asset = Some(if name == "parcel" {
                "AivParcel".into()
            } else {
                name.into()
            })
        }
    }
    l
}

fn offset([x, y]: Point, s: f64, dx: f64, dy: f64) -> Point {
    [x + s * dx, y + s * dy]
}
fn anchor(center: Point, s: f64, right: bool, stand: bool) -> Point {
    let sign = if right { 1. } else { -1. };
    if stand {
        offset(center, s, sign * 139., 65.)
    } else {
        offset(center, s, sign * 98., -16.)
    }
}
fn table(layers: &mut Vec<Layer>, p: Point, s: f64) {
    for (id, y, w, h, c) in [
        ("post", 92., 28., 110., "#45294A"),
        ("foot", 144., 96., 12., "#291D39"),
        ("top", 39., 102., 14., "#F5AE57"),
    ] {
        layers.push(shape(
            &format!("stand_{}_{id}", layers.len()),
            "pill",
            offset(p, s, 0., y),
            [s * w, s * h],
            c,
        ));
    }
}
fn install(story: &mut Story, id: &str, svg: &str) -> Result<()> {
    if let Some(a) = story.art.iter().find(|a| a.id == id) {
        ensure!(
            a.svg.as_deref() == Some(svg),
            "reserved action artwork {id}"
        );
    } else {
        story.art.push(Artwork {
            id: id.into(),
            svg: Some(svg.into()),
            png: None,
        });
    }
    Ok(())
}
const PARCEL: &str = r#"<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 64 64'><rect x='4' y='6' width='56' height='58' rx='5' fill='#D45332'/><rect x='1' y='3' width='62' height='19' rx='4' fill='#FF8253'/><rect x='25' y='3' width='14' height='61' fill='#FFDC76'/><rect x='42' y='30' width='13' height='11' fill='#FFF3CC'/></svg>"#;

impl Stage {
    pub(super) fn dress_set(
        &self,
        layers: &mut Vec<Layer>,
        grips: &mut Vec<direction::Interaction>,
        s: f64,
        duration: f64,
    ) {
        for (name, &location) in &self.props {
            let (i, right, stand) = match location {
                Location::Hand(i, r) => (i, r, false),
                Location::Stand(i, r) => (i, r, true),
            };
            let id = format!("actor_{i}");
            let actor = layers.iter_mut().find(|l| l.id.as_ref() == Some(&id));
            let center = if stand {
                self.mark(i)
            } else {
                let Some(l) = actor else { continue };
                l.natural = false;
                grips.push(direction::Interaction::grip(
                    i,
                    &format!("prop_{name}"),
                    right,
                    0.,
                    duration,
                    None,
                ));
                l.walk_path.as_ref().map_or(self.mark(i), |p| p[0])
            };
            let p = anchor(center, s, right, stand);
            if stand {
                table(layers, p, s)
            }
            layers.push(prop(name, p, s));
        }
    }

    fn performer(&self, i: usize, p: Point, s: f64, right: bool) -> Layer {
        Layer {
            id: Some(format!("actor_{i}")),
            kind: "character".into(),
            character: Some(self.wardrobe[i].clone()),
            scale: Some(s),
            center: Some(p),
            head: Some(if right {
                direction::Head::Right
            } else {
                direction::Head::Left
            }),
            ..Default::default()
        }
    }

    pub(super) fn action(
        &mut self,
        cue: &Cue,
        index: usize,
        i: usize,
        story: &mut Story,
    ) -> Result<Option<Scene>> {
        let (label, seconds) = match cue {
            Cue::Pick { duration, .. } => ("pick", duration.unwrap_or(1.4)),
            Cue::Give { duration, .. } => ("give", duration.unwrap_or(2.)),
            Cue::Place { duration, .. } => ("place", duration.unwrap_or(1.4)),
            Cue::Change { duration, .. } => ("change", duration.unwrap_or(1.2)),
            Cue::Drive { duration, .. } => ("drive", duration.unwrap_or(3.)),
            _ => return Ok(None),
        };
        let ticks = ms(seconds)?;
        ensure!(
            (200..=12000).contains(&ticks),
            "action duration must be 0.2–12 seconds"
        );
        let duration = ticks as f64 / 1000.;
        let mut scene = Scene {
            id: Some(format!("shot{}_{label}", index + 1)),
            duration,
            ..Default::default()
        };
        let [w, h] = self.size;
        let middle = [w / 2., h * 0.51];
        let mut layers = vec![];
        let busy = |a| {
            self.props
                .values()
                .any(|v| matches!(v,Location::Hand(b,_) if *b==a))
        };
        match cue {
            Cue::Change {
                outfit,
                wardrobe,
                shirt,
                ..
            } => {
                let mut style = story
                    .characters
                    .iter()
                    .find(|c| c.id == self.wardrobe[i])
                    .and_then(|c| c.human.clone())
                    .context("costumes require a human character")?;
                match (outfit, wardrobe) {
                    (Some(outfit), None) => style.outfit = outfit.clone(),
                    (None, Some(key)) => style.wear(&story.wardrobes, key)?,
                    _ => bail!("change needs exactly one of outfit or wardrobe"),
                }
                if let Some(c) = shirt {
                    style.shirt = color(c)?.into()
                }
                let id = format!("Wardrobe{}", index + 1);
                ensure!(
                    !story.characters.iter().any(|c| c.id == id),
                    "reserved costume id {id}"
                );
                let mut c = motion::Character::performer(id.clone(), i);
                c.human = Some(style);
                story.characters.push(c);
                self.wardrobe[i] = id;
                let s = (h / 510.).min(w / 370.);
                let mut l = self.performer(i, middle, s, true);
                l.head = None;
                l.expression = Some("happy".into());
                layers.push(l);
                if let Some((name, Location::Hand(_, r))) = self
                    .props
                    .iter()
                    .find(|(_, v)| matches!(v,Location::Hand(a,_) if *a==i))
                {
                    layers.push(prop(name, anchor(middle, s, *r, false), s));
                    scene.interactions.push(direction::Interaction::grip(
                        i,
                        &format!("prop_{name}"),
                        *r,
                        0.,
                        duration,
                        None,
                    ));
                }
            }
            Cue::Drive { vehicle, .. } => {
                ensure!(!busy(i), "place or give the prop before driving");
                layers = self.drive(i, vehicle, duration, story)?;
            }
            Cue::Pick { prop: name_id, .. }
            | Cue::Place { prop: name_id, .. }
            | Cue::Give { prop: name_id, .. } => {
                name(Some(name_id), "", 0)?;
                ensure!(name_id.len() <= 59, "prop name too long");
                match name_id.as_str() {
                    "parcel" => install(story, "AivParcel", PARCEL)?,
                    "star" | "ball" => {}
                    _ => ensure!(
                        story.art.iter().any(|a| a.id == *name_id),
                        "unknown prop {name_id}, use parcel, star, ball or an art id"
                    ),
                }
                let location = self.props.get(name_id).copied();
                let id = format!("prop_{name_id}");
                let grips = &mut scene.interactions;
                if let Cue::Give { to, .. } = cue {
                    let j = self.index(to)?;
                    ensure!(
                        i != j && self.active.contains(&j) && !busy(j),
                        "recipient must be another onstage actor with free hands"
                    );
                    ensure!(
                        matches!(location,Some(Location::Hand(a,_)) if a==i),
                        "giver must hold {name_id}"
                    );
                    // Two-shot insert preserves screen order and places both wrists within reach.
                    let s = (h / 490.).min(w / 630.);
                    let right = i < j;
                    let dx = if right { 155. } else { -155. };
                    let a = offset(middle, s, -dx, 0.);
                    let b = offset(middle, s, dx, 0.);
                    for (k, center, side) in [(i, a, right), (j, b, !right)] {
                        let mut l = self.performer(k, center, s, side);
                        l.look_at = Some(motion::Target::Point(middle));
                        layers.push(l);
                    }
                    let meet = offset(middle, s, 0., -12.);
                    let half = (ticks / 2) as f64 / 1000.;
                    layers.push(prop(name_id, anchor(a, s, right, false), s));
                    grips.push(direction::Interaction::grip(
                        i,
                        &id,
                        right,
                        0.,
                        half,
                        Some(meet),
                    ));
                    grips.push(direction::Interaction::grip(
                        j,
                        &id,
                        !right,
                        half,
                        duration,
                        Some(anchor(b, s, !right, false)),
                    ));
                    self.props
                        .insert(name_id.clone(), Location::Hand(j, !right));
                } else {
                    let pick = matches!(cue, Cue::Pick { .. });
                    let right = match (pick, location) {
                        (true, None) => i * 2 < self.cast.len(),
                        (true, Some(Location::Stand(a, r))) if a == i => r,
                        (false, Some(Location::Hand(a, r))) if a == i => r,
                        _ => bail!("{} cannot {label} {name_id} here", self.cast[i]),
                    };
                    if pick {
                        ensure!(!busy(i), "actor already holds a prop");
                    }
                    if !pick || location.is_none() {
                        ensure!(
                            !self
                                .props
                                .values()
                                .any(|p| matches!(p,Location::Stand(a,_) if *a==i)),
                            "stand is occupied"
                        )
                    }
                    let s = (h / 505.).min(w / 410.);
                    let center = offset(middle, s, if right { -36. } else { 36. }, 0.);
                    let stand = anchor(center, s, right, true);
                    let hand = anchor(center, s, right, false);
                    let mut l = self.performer(i, center, s, right);
                    l.look_at = Some(motion::Target::Point(stand));
                    layers.push(l);
                    table(&mut layers, stand, s);
                    let (from, to, next) = if pick {
                        (stand, hand, Location::Hand(i, right))
                    } else {
                        (hand, stand, Location::Stand(i, right))
                    };
                    layers.push(prop(name_id, from, s));
                    grips.push(direction::Interaction::grip(
                        i,
                        &id,
                        right,
                        0.,
                        duration,
                        Some(to),
                    ));
                    self.props.insert(name_id.clone(), next);
                }
            }
            _ => unreachable!(),
        }
        scene.input_layers = Some(layers);
        Ok(Some(scene))
    }
}

impl Stage {
    fn drive(
        &self,
        i: usize,
        vehicle: &Vehicle,
        duration: f64,
        story: &mut Story,
    ) -> Result<Vec<Layer>> {
        let [w, h] = self.size;
        let s = (w / 920.).min(h / 640.);
        let y = h * 0.79 - 151. * s;
        let mut layers = vec![shape(
            "road",
            "rect",
            [w / 2., h * 0.87],
            [w, h * 0.26],
            "#35334A",
        )];
        let mut stripes = shape(
            "stripe",
            "rect",
            [w * 0.03, h * 0.91],
            [w * 0.07, h * 0.009],
            "#FFDEA1",
        );
        stripes.count = Some(8);
        stripes.step = Some([w * 0.13, 0.]);
        layers.push(stripes);
        let travel = w + 660. * s;
        let moving = |mut l: Layer, dx: f64, dy: f64, spin: bool| {
            let p = offset([-330. * s, y], s, dx, dy);
            l.center = Some(p);
            l.keys.push(Key {
                at: duration,
                center: Some([p[0] + travel, p[1]]),
                rotation: spin.then_some(travel / (s * 55.) * 180. / std::f64::consts::PI),
                ease: Some("linear".into()),
                ..Default::default()
            });
            l
        };
        layers.push(moving(
            shape("shade", "ellipse", [0.; 2], [640. * s, 29. * s], "#24203A"),
            0.,
            148.,
            false,
        ));
        let truck = matches!(vehicle, Vehicle::Truck);
        if truck {
            layers.push(moving(
                shape("cargo", "rect", [0.; 2], [288. * s, 229. * s], "#FFF1CD"),
                -141.,
                -63.,
                false,
            ));
            layers.push(moving(
                shape("cargoBand", "rect", [0.; 2], [288. * s, 40. * s], "#EF7650"),
                -141.,
                -20.,
                false,
            ));
            layers.push(moving(
                shape("cargoLogo", "star", [0.; 2], [106. * s; 2], "#FFAA30"),
                -141.,
                -84.,
                false,
            ));
        }
        let mut driver = self.performer(i, [0.; 2], s * 0.78, true);
        driver.pose = Some(direction::Pose::Sit);
        layers.push(moving(driver, if truck { 110. } else { -42. }, -68., false));
        let paint = if truck { "#0D939A" } else { "#F54F45" };
        let glass = if truck { 176. } else { 70. };
        layers.push(moving(
            shape("screen", "pill", [0.; 2], [19. * s, 140. * s], "#ADDFEF"),
            glass,
            -62.,
            false,
        ));
        layers.push(moving(
            shape("bodywork", "pill", [0.; 2], [610. * s, 149. * s], paint),
            0.,
            31.,
            false,
        ));
        layers.push(moving(
            shape("trim", "pill", [0.; 2], [580. * s, 13. * s], "#2C2542"),
            0.,
            71.,
            false,
        ));
        layers.push(moving(
            shape("headlamp", "pill", [0.; 2], [61. * s, 32. * s], "#FFF6BA"),
            267.,
            18.,
            false,
        ));
        layers.push(moving(
            shape("handle", "pill", [0.; 2], [45. * s, 10. * s], "#FFEECC"),
            -28.,
            -8.,
            false,
        ));
        install(
            story,
            "AivWheel",
            r#"<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 110 110'><circle cx='55' cy='55' r='55' fill='#1D1B32'/><circle cx='55' cy='55' r='34' fill='#ECE4CF'/><path d='M49 26H61V84H49Z M26 49H84V61H26Z' fill='#79738A'/><circle cx='55' cy='55' r='14' fill='#37314A'/></svg>"#,
        )?;
        for (id, x) in [("rear", -185.), ("front", 185.)] {
            layers.push(moving(
                Layer {
                    id: Some(id.into()),
                    kind: "image".into(),
                    asset: Some("AivWheel".into()),
                    size: Some([110. * s; 2]),
                    ..Default::default()
                },
                x,
                95.,
                true,
            ));
        }
        Ok(layers)
    }
}
