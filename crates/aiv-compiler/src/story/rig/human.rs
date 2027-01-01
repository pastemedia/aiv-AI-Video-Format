//! Human artwork shares the character rig's shoulder, wrist and face anchors.
use super::*;
use acting::Gesture;
mod art;
pub(in crate::story) mod views;
mod wardrobe;
use wardrobe::{Age, Build, Hat};
pub(in crate::story) use wardrobe::{Wardrobe, prepare};

pub(in crate::story) type Artwork = std::collections::BTreeMap<String, String>;
#[derive(Clone, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
enum Hair {
    #[default]
    Crop,
    Bob,
    Curls,
    Bun,
    Puffs,
    Quiff,
    Ponytail,
    Braids,
    Waves,
    Buzz,
}
#[derive(Clone, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub(in crate::story) enum Outfit {
    #[default]
    Tee,
    Jacket,
    Hoodie,
    Sailor,
    Overalls,
    Blazer,
    Sweater,
    Tunic,
}
#[derive(Clone, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub(in crate::story) struct Style {
    features: Option<facial::Features>,
    head_scale: Option<f64>,
    torso_width: Option<f64>,
    age: Age,
    build: Build,
    wardrobe: Option<String>,
    hat: Option<Hat>,
    hat_color: Option<String>,
    earrings: Option<String>,
    headwear: Option<String>,
    #[serde(skip)]
    palette: Option<illustration::Palette>,
    glasses: Option<String>,
    scarf: Option<String>,
    cape: Option<String>,
    wind: f64,
    badge: Option<String>,
    skin: String,
    hair: Hair,
    hair_color: String,
    pub(in crate::story) outfit: Outfit,
    pub(in crate::story) shirt: String,
    pants: String,
    shoes: String,
}
impl Default for Style {
    fn default() -> Self {
        Self {
            features: None,
            head_scale: None,
            torso_width: None,
            age: Age::Adult,
            build: Build::Regular,
            wardrobe: None,
            hat: None,
            hat_color: None,
            earrings: None,
            headwear: None,
            palette: None,
            glasses: None,
            scarf: None,
            cape: None,
            wind: 0.65,
            badge: None,
            skin: "#DE986E".into(),
            hair: Hair::Crop,
            hair_color: "#352036".into(),
            outfit: Outfit::Tee,
            shirt: "#119A99".into(),
            pants: "#263652".into(),
            shoes: "#EC634C".into(),
        }
    }
}
impl Style {
    pub(in crate::story) fn performer(slot: usize) -> Self {
        let (hair, outfit, shirt, skin) = match slot {
            0 => (Hair::Bun, Outfit::Jacket, "#EB7257", "#BA744F"),
            1 => (Hair::Curls, Outfit::Hoodie, "#258E94", "#FFBD85"),
            2 => (Hair::Bob, Outfit::Tee, "#E5A434", "#98583D"),
            3 => (Hair::Crop, Outfit::Jacket, "#5865A6", "#F1A576"),
            4 => (Hair::Bun, Outfit::Tee, "#488650", "#E0A583"),
            _ => (Hair::Curls, Outfit::Jacket, "#AF5181", "#794734"),
        };
        Self {
            hair,
            outfit,
            shirt: shirt.into(),
            skin: skin.into(),
            ..Default::default()
        }
    }
    pub(in crate::story) fn apply_palette(&mut self, palette: illustration::Palette) {
        self.palette = Some(palette);
        if let Some(f) = &mut self.features {
            f.resolve(palette);
        }
        for color in [
            &mut self.shirt,
            &mut self.hair_color,
            &mut self.shoes,
            &mut self.pants,
        ]
        .into_iter()
        .chain(self.hat_color.iter_mut())
        .chain(self.earrings.iter_mut())
        .chain(self.glasses.iter_mut())
        .chain(self.scarf.iter_mut())
        .chain(self.cape.iter_mut())
        {
            palette.resolve(color);
        }
    }
    pub(in crate::story) fn validate(&self) -> Result<()> {
        if let Some(f) = &self.features {
            f.validate()?;
        }
        ensure!((0.0..=1.).contains(&self.wind), "wind must be 0 to 1");
        ensure!(
            self.hat.is_none() || self.headwear.is_none(),
            "choose hat or headwear"
        );
        ensure!(
            self.hat.is_some() || self.hat_color.is_none(),
            "hatColor needs hat"
        );
        for c in self
            .earrings
            .iter()
            .chain(&self.hat_color)
            .chain(&self.glasses)
            .chain(&self.scarf)
            .chain(&self.cape)
        {
            color(c)?;
        }
        ensure!(
            (0.8..=1.25).contains(&self.head_scale()),
            "headScale must be 0.8–1.25"
        );
        ensure!(
            (0.85..=1.2).contains(&self.torso_width()),
            "torsoWidth must be 0.85–1.2"
        );
        for id in self.badge.iter().chain(&self.headwear) {
            name(Some(id), "", 0)?;
        }
        for v in [
            &self.skin,
            &self.hair_color,
            &self.shirt,
            &self.pants,
            &self.shoes,
        ] {
            color(v)?;
        }
        Ok(())
    }
}
pub(super) fn save(svg: String, artwork: &mut Artwork) -> String {
    let id = format!("Cast_{}", &aiv_container::hash(svg.as_bytes())[..32]);
    artwork.entry(id.clone()).or_insert(svg);
    id
}
fn paint(l: &mut Layer, view: &str, body: String, artwork: &mut Artwork) {
    l.asset = Some(save(
        format!("<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 {view}'>{body}</svg>"),
        artwork,
    ));
}
pub(super) fn face(parts: &mut [Layer], artwork: &mut Artwork) {
    for l in parts {
        let Some(alias) = l.asset.as_deref() else {
            if l.id.as_deref() == Some("rest") {
                l.color = Some("#482334".into());
                l.center = Some([0., 39.]);
            }
            continue;
        };
        let Some(slot) = alias.strip_prefix("AivBot_") else {
            continue;
        };
        if let Some(svg) = robot::face(slot, true) {
            l.size = Some([160., 120.]);
            l.center = Some([0., 20.]);
            l.asset = Some(save(svg, artwork));
        } else if l.size != Some([160., 80.])
            && let Some(svg) = robot::asset(alias)
        {
            l.center = Some([0., 39.]);
            l.asset = Some(save(svg.replace("#86FFE2", "#311D30"), artwork));
        }
    }
}

pub(super) fn dress(
    style: &Style,
    actor: &Layer,
    parts: &mut Vec<Layer>,
    duration: u64,
    artwork: &mut Artwork,
    views: &[views::View],
) {
    let mut extra = vec![];
    for p in parts.iter_mut() {
        let id = p.id.clone().unwrap();
        let left = id.starts_with("left");
        let side = if left { "left" } else { "right" };
        let sign = if left { -1. } else { 1. };
        if (id.ends_with("Arm") || id.ends_with("Forearm") || id.ends_with("Leg"))
            && let Some(size) = &mut p.size
        {
            size[0] *= match style.build {
                Build::Regular => 1.,
                Build::Slim => 0.88,
                Build::Broad => 1.14,
            };
        }
        match id.as_str() {
            "face" => {
                p.human_face = true;
                p.features = style.features.clone();
                p.scale = Some(0.62);
            }
            "head" => {
                p.size = Some([156., 156.]);
                if style.head_scale() != 1. {
                    p.scale = Some(style.head_scale());
                }
                p.pivot = Some([0., 64.]);
                paint(p, "160 160", art::head(style), artwork);
            }
            "body" => {
                p.size = Some([130. * style.torso_width(), 126.]);
                paint(p, "130 126", art::body(style), artwork)
            }
            "leftArm" | "rightArm" => paint(p, "48 96", art::limb(&style.shirt, false), artwork),
            "leftForearm" | "rightForearm" => {
                let bare = matches!(style.outfit, Outfit::Tee);
                paint(
                    p,
                    "48 96",
                    art::limb(if bare { &style.skin } else { &style.shirt }, bare),
                    artwork,
                );
            }
            "leftHand" | "rightHand" => {
                let initial = if left {
                    actor.left_gesture
                } else {
                    actor.gesture
                }
                .unwrap_or_default();
                p.size = Some([45., 52.]);
                p.pivot = Some([0., -9.]);
                paint(p, "52 60", art::hand(style, initial, left), artwork);
                if !left && !actor.hand_cues.is_empty() {
                    p.end = Some(seconds(actor.hand_cues[0].0));
                    for (j, &(at, g)) in actor.hand_cues.iter().enumerate() {
                        let mut hand = p.clone();
                        hand.id = Some(format!("rightHand{}", j + 2));
                        hand.start = Some(seconds(at));
                        hand.end = actor.hand_cues.get(j + 1).map(|v| seconds(v.0));
                        paint(&mut hand, "52 60", art::hand(style, g, false), artwork);
                        extra.push(hand);
                    }
                }
            }
            "leftLeg" | "rightLeg" => {
                paint(p, "48 96", art::limb(&style.pants, false), artwork);
                let mut shin = Layer {
                    kind: "image".into(),
                    id: Some(format!("{side}Shin")),
                    parent: Some(id),
                    size: p.size,
                    center: Some([0., 60.]),
                    pivot: p.pivot,
                    ..Default::default()
                };
                paint(&mut shin, "48 96", art::limb(&style.pants, false), artwork);
                if !actor.drive.walks.is_empty()
                    || actor.drive.strides > 0
                    || actor.action.as_deref() == Some("walk")
                {
                    gait(actor, sign, duration, p, &mut shin, views);
                } else {
                    // Keep the ankle at floor height when the torso bows or rises.
                    let bend = |angle: &mut f64, center: &mut [f64; 2]| {
                        *angle = angle.clamp(-36., 36.);
                        center[1] = 49. + 125. * (1. - angle.to_radians().cos());
                        -2. * *angle
                    };
                    shin.rotation = Some(bend(
                        p.rotation.get_or_insert(0.),
                        p.center.as_mut().unwrap(),
                    ));
                    for k in &mut p.keys {
                        let angle = bend(k.rotation.as_mut().unwrap(), k.center.as_mut().unwrap());
                        shin.keys.push(Key {
                            at: k.at,
                            rotation: Some(angle),
                            ..Default::default()
                        });
                    }
                }
                extra.push(shin);
            }
            "leftFoot" | "rightFoot" => {
                p.parent = Some(format!("{side}Shin"));
                p.center = Some([sign * 7., 65.]);
                p.size = Some([62., 38.]);
                paint(p, "72 44", art::shoe(style, left), artwork);
            }
            _ => (),
        }
    }
    locomotion::animate(actor, parts, &mut extra);
    accessories(style, duration, &mut extra, artwork);
    parts.extend(extra);
    for side in ["left", "right"] {
        let shin = parts
            .iter()
            .find(|p| p.id.as_deref() == Some(&format!("{side}Shin")))
            .unwrap();
        let thigh = parts
            .iter()
            .find(|p| p.id.as_deref() == Some(&format!("{side}Leg")))
            .unwrap();
        let keys = thigh
            .keys
            .iter()
            .zip(&shin.keys)
            .map(|(a, b)| Key {
                at: a.at,
                rotation: Some(-a.rotation.unwrap() - b.rotation.unwrap()),
                ease: a.ease.clone(),
                ..Default::default()
            })
            .collect();
        let initial = -thigh.rotation.unwrap_or(0.) - shin.rotation.unwrap_or(0.);
        let foot = parts
            .iter_mut()
            .find(|p| p.id.as_deref() == Some(&format!("{side}Foot")))
            .unwrap();
        foot.rotation = Some(initial);
        foot.keys = keys;
    }
    // Keep the shoes in front of the shins and the torso over the hips.
    parts.sort_by_key(|p| match p.id.as_deref() {
        Some("cape" | "hem" | "pony" | "tuft") => 0,
        Some("leftLeg" | "rightLeg") => 1,
        Some("leftShin" | "rightShin") => 2,
        Some("leftFoot" | "rightFoot") => 3,
        _ => 4,
    });
}

// Two-link inverse kinematics, alternating stance and swing. Bend the knee
// during the recovery half of each stride and keep the sole horizontal.
fn gait(
    actor: &Layer,
    sign: f64,
    duration: u64,
    leg: &mut Layer,
    shin: &mut Layer,
    views: &[views::View],
) {
    let cycles = if actor.drive.strides == 0 {
        duration.div_ceil(960).clamp(1, 16) as usize
    } else {
        actor.drive.strides
    };
    let fallback = [(0, duration, cycles)];
    let walks = if actor.drive.walks.is_empty() {
        &fallback[..]
    } else {
        &actor.drive.walks[..]
    };
    leg.keys.clear();
    leg.rotation = None;
    let start = actor.center.unwrap_or_default();
    let mut last = 0;
    for &(begin, end, cycles) in walks {
        let span = end - begin;
        let n = (cycles * 8).min(128).min(span as usize);
        if begin > last {
            for limb in [&mut *leg, &mut *shin] {
                limb.keys.push(Key {
                    at: seconds(begin),
                    rotation: Some(0.),
                    ease: Some("linear".into()),
                    ..Default::default()
                });
            }
        }
        last = end;
        let x_at =
            |u: f64| motion::sample(actor, begin as f64 + span as f64 * u.clamp(0., 1.), start)[0];
        let period = 1. / cycles as f64;
        for i in 1..=n {
            let u = i as f64 / n as f64;
            let phase = (u * cycles as f64 + if sign < 0. { 0.5 } else { 0. }).fract();
            let mid = u + (0.25 - phase) * period;
            let anchor = |t: f64| {
                if t <= 0.25 * period {
                    x_at(0.)
                } else if t >= 1. - 0.25 * period {
                    x_at(1.)
                } else {
                    x_at(t)
                }
            };
            let alpha = ((phase - 0.5) * 2.).max(0.);
            let ground = anchor(mid)
                + (anchor(mid + period) - anchor(mid)) * alpha * alpha * (3. - 2. * alpha);
            let x = ((ground - x_at(u)) / actor.scale.unwrap_or(1.)).clamp(-48., 48.);
            let height = if actor.drive.runs.contains(&begin) {
                36.
            } else {
                18.
            };
            let lift = height * (std::f64::consts::PI * alpha).sin();
            let y = (125f64.powi(2) - x * x).sqrt() - lift;
            let d = x.hypot(y).min(125.);
            let knee = ((d * d - 60. * 60. - 65. * 65.) / (2. * 60. * 65.))
                .clamp(-1., 1.)
                .acos()
                * views::bend(
                    views,
                    begin as f64 + u * span as f64,
                    if actor.drive.walks.is_empty() {
                        sign
                    } else {
                        (x_at(1.) - x_at(0.)).signum()
                    },
                );
            let hip = (-x).atan2(y) - (65. * knee.sin()).atan2(60. + 65. * knee.cos());
            for (limb, angle) in [(&mut *leg, hip), (&mut *shin, knee)] {
                limb.keys.push(Key {
                    at: seconds(begin) + seconds(span) * u,
                    rotation: Some(angle.to_degrees()),
                    ease: Some("linear".into()),
                    ..Default::default()
                });
            }
        }
    }
}

// Attach artwork to the local joint so accessories follow turns and poses.
fn accessories(style: &Style, duration: u64, extra: &mut Vec<Layer>, artwork: &mut Artwork) {
    let item = |id: &str, parent: &str, center, size| Layer {
        id: Some(id.into()),
        kind: "image".into(),
        parent: Some(parent.into()),
        center: Some(center),
        size: Some(size),
        ..Default::default()
    };
    // Linked sections trail their head or shoulder, with a delayed gust at the tip.
    for hair in [false, true] {
        let (ids, root, anchor, width, height, color) = if hair {
            if !matches!(style.hair, Hair::Ponytail) {
                continue;
            }
            (
                ["pony", "tuft"],
                "head",
                [-51., -110.],
                62.,
                79.,
                &style.hair_color,
            )
        } else {
            let Some(color) = &style.cape else { continue };
            (
                ["cape", "hem"],
                "body",
                [-14., -44.],
                144. * style.torso_width(),
                110.,
                color,
            )
        };
        for i in 0..2 {
            let mut strip = item(
                ids[i],
                if i == 0 { root } else { ids[0] },
                if i == 0 { anchor } else { [0., height * 0.70] },
                [width, height],
            );
            strip.pivot = Some([0., -height * 0.4]);
            let angle = |t: u64| {
                let phase = std::f64::consts::TAU * t as f64 / if hair { 1150. } else { 1650. };
                let wave = (phase - i as f64 * 0.85).sin();
                if i == 1 {
                    -8. + style.wind * 20. * wave
                } else if hair {
                    31. + style.wind * (22. + 13. * wave)
                } else {
                    10. + style.wind * (25. + 11. * wave)
                }
            };
            strip.rotation = Some(angle(0));
            if style.wind > 0. {
                let steps = duration.div_ceil(125).clamp(1, 96);
                for k in 1..=steps {
                    let t = duration * k / steps;
                    strip.keys.push(Key {
                        at: seconds(t),
                        rotation: Some(angle(t)),
                        ..Default::default()
                    });
                }
            }
            let d = match (hair, i) {
                (true, 0) => "M50 0Q-19 12 16 93Q57 108 79 88Q122 5 50 0Z",
                (true, _) => "M24 0Q-17 68 76 100Q54 83 83 42Q97 -4 24 0Z",
                (false, 0) => "M20 0H80L97 90Q50 107 3 90Z",
                (false, _) => "M7 0H93L100 95Q74 76 55 96Q36 78 0 99Z",
            };
            paint(
                &mut strip,
                "100 100",
                format!(
                    "<g fill='{color}'><path d='{d}'/><path d='M32 15Q20 40 29 74L37 35Z' fill='white' opacity='.16'/></g>"
                ),
                artwork,
            );
            extra.push(strip);
        }
    }
    if let Some(color) = &style.glasses {
        let mut glasses = item("glasses", "face", [0., 4.], [160., 64.]);
        paint(
            &mut glasses,
            "160 64",
            format!(
                "<g stroke='{color}' stroke-width='5' fill='none'><circle cx='42' cy='32' r='29'/><circle cx='118' cy='32' r='29'/><path d='M71 29Q80 23 89 29M0 25L13 28M147 28L160 25'/></g>"
            ),
            artwork,
        );
        extra.push(glasses);
    }
    if let Some(hat) = style.hat {
        let mut cap = item("hat", "head", [0., -119.], [174., 88.]);
        paint(
            &mut cap,
            "174 88",
            art::hat(hat, style.hat_color.as_ref().unwrap_or(&style.shirt)),
            artwork,
        );
        extra.push(cap);
    }
    if let Some(alias) = &style.headwear {
        let mut hat = item("headwear", "head", [0., -129.], [180., 90.]);
        hat.asset = Some(alias.clone());
        extra.push(hat);
    }
    if let Some(alias) = &style.badge {
        let mut badge = item(
            "badge",
            "body",
            [28. * style.torso_width(), -4.],
            [28., 28.],
        );
        badge.asset = Some(alias.clone());
        extra.push(badge);
    }
    if let Some(color) = &style.scarf {
        // Two linked ribbons swing with a phase delay at the free end.
        let steps = duration.div_ceil(180).clamp(1, 96);
        for (i, (id, parent, anchor)) in [
            ("scarf", "body", [-27., -43.]),
            ("fringe", "scarf", [0., 43.]),
        ]
        .into_iter()
        .enumerate()
        {
            let mut strip = item(id, parent, anchor, [26., 54.]);
            strip.pivot = Some([0., -21.]);
            let angle = |t: u64| {
                let phase = std::f64::consts::TAU * t as f64 / 1300.;
                if i == 0 {
                    19. + 9. * phase.sin()
                } else {
                    -8. + 16. * (phase - 0.95).sin()
                }
            };
            strip.rotation = Some(angle(0));
            for k in 1..=steps {
                let t = duration * k / steps;
                strip.keys.push(Key {
                    at: seconds(t),
                    rotation: Some(angle(t)),
                    ..Default::default()
                });
            }
            paint(
                &mut strip,
                "26 54",
                format!(
                    "<path fill='{color}' d='M1 0H25V54L1 51Z'/><path fill='#FFFFFF' opacity='.36' d='M1 39L25 42V47L1 44Z'/>"
                ),
                artwork,
            );
            extra.push(strip);
        }
        let mut collar = item("collar", "body", [0., -45.], [112., 42.]);
        paint(
            &mut collar,
            "112 42",
            format!("<path fill='{color}' d='M2 3Q56 23 110 3L106 29Q50 50 6 29Z'/>"),
            artwork,
        );
        extra.push(collar);
    }
}
