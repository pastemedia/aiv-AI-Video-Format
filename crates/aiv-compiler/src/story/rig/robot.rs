//! A small original, front-facing SVG puppet. All angles are local joint angles.
use super::*;

pub(in crate::story) const FACES: [&str; 11] = [
    "neutral",
    "happy",
    "blink",
    "surprised",
    "sad",
    "talk",
    "angry",
    "wink",
    "laugh",
    "curious",
    "sleepy",
];
pub(super) fn face(name: &str, human: bool) -> Option<String> {
    let eyes = name.strip_prefix("eyes_");
    let lips = name.strip_prefix("lips_");
    let name = eyes.or(lips).unwrap_or(name);
    let mouth = match name {
        "laugh" => "M64 52H96Q80 83 64 52Z",
        "curious" => "M74 59Q84 52 90 59",
        "sleepy" => "M73 57Q80 63 87 57",
        "neutral" => "M72 58 H88",
        "happy" | "wink" => "M65 54 Q80 72 95 54",
        "sad" | "angry" => "M68 64 Q80 49 92 64",
        "surprised" => "M80 51 A7 8 0 1 0 80.1 51",
        "talk" => "M68 52 H92 Q90 70 80 70 Q70 70 68 52Z",
        "blink" => "M70 56 Q80 63 90 56",
        _ => return None,
    };
    let height = if human { 120 } else { 80 };
    let ink = if human { "#311D30" } else { "#86FFE2" };
    let closed = if human { ink } else { "#80FFE2" };
    let blush = if human { "#EC796E" } else { "#FC9482" };
    let mut s = format!("<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 160 {height}'>");
    if lips.is_none() {
        if human {
            s += "<g transform='translate(0 11)'>";
        }
        for x in [42, 118] {
            if name == "sleepy" {
                s += &format!(
                    "<path d='M{} 32q11 11 22 0' stroke='{closed}' stroke-width='6' stroke-linecap='round' fill='none'/>",
                    x - 11
                );
            } else if matches!(name, "blink" | "laugh") || (name == "wink" && x == 118) {
                s += &format!(
                    "<path d='M{} 36 q10 -10 20 0' stroke='{closed}' stroke-width='7' stroke-linecap='round' fill='none'/>",
                    x - 10
                );
            } else {
                let r = if name == "surprised" { 15 } else { 11 };
                s += &format!(
                    "<ellipse cx='{x}' cy='33' rx='{r}' ry='16' fill='{ink}'/><circle cx='{}' cy='27' r='4' fill='white'/>",
                    x - 3
                );
            }
        }
        if name == "curious" {
            s += &format!(
                "<path d='M27 11Q41 -3 55 8M106 13L131 17' stroke='{ink}' stroke-width='5' fill='none' stroke-linecap='round'/>"
            );
        }
        if name == "angry" || name == "sad" {
            let d = if name == "angry" {
                "M27 8L56 17M104 17L133 8"
            } else {
                "M27 16L56 6M104 6L133 16"
            };
            s += &format!("<path d='{d}' stroke='{ink}' stroke-linecap='round' stroke-width='6'/>");
        }
        if human {
            s += "</g>";
        }
    }
    if eyes.is_some() {
        s += "</svg>";
        return Some(s);
    }
    if human {
        s += "<g transform='translate(0 32)'>";
    }
    s += &format!(
        "<path d='{mouth}' fill='none' stroke='{ink}' stroke-width='6' stroke-linecap='round'/><g fill='{blush}'><ellipse cx='25' cy='55' rx='9' ry='4'/><ellipse cx='135' cy='55' rx='9' ry='4'/></g>"
    );
    if human {
        s += "</g>";
    }
    s += "</svg>";
    Some(s)
}
pub(in crate::story) fn asset(alias: &str) -> Option<String> {
    let (size, body) = match alias.strip_prefix("AivBot_")? {
        "open" => (
            "36 24",
            "<ellipse cx='18' cy='12' rx='12' ry='10' fill='#081932' stroke='#86FFE2' stroke-width='3'/><ellipse cx='18' cy='17' rx='7' ry='3' fill='#FF9285'/>",
        ),
        "round" => (
            "36 24",
            "<ellipse cx='18' cy='12' rx='7' ry='9' fill='#081932' stroke='#86FFE2' stroke-width='4'/>",
        ),
        "wide" => (
            "36 24",
            "<path d='M2 7H34Q18 30 2 7Z' fill='#081932' stroke='#86FFE2' stroke-width='3'/>",
        ),
        "teeth" => (
            "36 24",
            "<rect x='3' y='7' width='30' height='10' rx='5' fill='#F8FFFF'/><path d='M4 12H32' stroke='#40778C' stroke-width='2'/>",
        ),
        "bite" => (
            "36 24",
            "<path d='M5 6H31L27 13H9Z' fill='white'/><path d='M6 16Q18 19 30 16' stroke='#86FFE2' fill='none' stroke-width='4'/>",
        ),
        "tongue" => (
            "36 24",
            "<ellipse cx='18' cy='12' rx='13' ry='7' fill='#081932' stroke='#86FFE2' stroke-width='3'/><ellipse cx='18' cy='15' rx='6' ry='5' fill='#FF9285'/>",
        ),
        "mid" => (
            "36 24",
            "<ellipse cx='18' cy='12' rx='12' ry='5' fill='#081932' stroke='#86FFE2' stroke-width='3'/>",
        ),
        "speech" => (
            "32 22",
            r#"<ellipse cx='16' cy='11' rx='15' ry='10' fill='#86FFE2'/><ellipse cx='16' cy='9' rx='11' ry='6' fill='#152841'/>"#,
        ),
        "head" => (
            "220 184",
            r#"<path d='M110 50V12' stroke='#223557' stroke-width='9'/><circle cx='110' cy='13' r='12' fill='#FF7351'/><rect x='2' y='82' width='216' height='64' rx='22' fill='#EC613E'/><rect x='14' y='34' width='192' height='148' rx='58' fill='#A0C0CF'/><rect x='14' y='30' width='192' height='144' rx='58' fill='#FFFAE7'/><rect x='27' y='53' width='166' height='103' rx='43' fill='#152841'/><path d='M47 76 Q63 57 105 63' stroke='#304C65' fill='none' stroke-width='7' stroke-linecap='round'/>"#,
        ),
        "body" => (
            "130 126",
            r#"<rect x='1' y='0' width='128' height='126' rx='43' fill='#A0C0CF'/><rect x='1' y='1' width='128' height='112' rx='43' fill='#FFF8E6'/><rect x='22' y='38' width='86' height='52' rx='17' fill='#233752'/><path d='M65 78L44 58C39 43 58 42 65 53C73 42 91 43 86 58Z' fill='#FF7351'/><circle cx='112' cy='101' r='4' fill='#FA9946'/>"#,
        ),
        "link" => (
            "48 96",
            r#"<rect x='6' y='3' width='36' height='90' rx='18' fill='#223557'/><rect x='2' y='21' width='44' height='54' rx='17' fill='#A0C0CF'/><rect x='3' y='19' width='42' height='47' rx='18' fill='#FFF9E7'/><circle cx='24' cy='18' r='11' fill='#FF825B'/>"#,
        ),
        "hand" => (
            "60 56",
            r#"<rect x='9' y='0' width='50' height='54' rx='24' fill='#FA694A'/><ellipse cx='11' cy='20' rx='10' ry='14' fill='#FF9164'/><path d='M23 40Q33 46 45 38' stroke='#BF4933' stroke-width='5' fill='none' stroke-linecap='round'/>"#,
        ),
        "shoe" => (
            "72 44",
            r#"<rect x='1' y='1' width='70' height='42' rx='19' fill='#223557'/><rect x='1' y='1' width='70' height='32' rx='16' fill='#FC7956'/><path d='M18 12H39' stroke='#FFBA84' stroke-width='6' stroke-linecap='round'/>"#,
        ),
        other => return face(other, false),
    };
    Some(format!(
        "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 {size}'>{body}</svg>"
    ))
}

fn part(
    id: &str,
    parent: Option<&str>,
    asset: &str,
    xy: [f64; 2],
    size: [f64; 2],
    pivot_y: f64,
) -> Layer {
    Layer {
        id: Some(id.into()),
        parent: parent.map(str::to_string),
        asset: Some(format!("AivBot_{asset}")),
        kind: "image".into(),
        center: Some(xy),
        size: Some(size),
        pivot: Some([0., pivot_y]),
        ..Default::default()
    }
}

pub(super) fn speech(l: &Layer, result: &mut Vec<Layer>) {
    let speaking = !l.drive.mouth.is_empty() || !l.drive.speech.is_empty();
    if speaking {
        let rest = Layer {
            id: Some("rest".into()),
            kind: "pill".into(),
            size: Some([23., 4.]),
            center: Some([0., 19.]),
            color: Some("#86FFE2".into()),
            ..Default::default()
        };
        if l.drive.turns.is_empty() {
            result.push(rest);
        } else {
            for (i, &(start, end)) in l.drive.turns.iter().enumerate() {
                result.push(Layer {
                    id: Some(format!("rest{i}")),
                    start: Some(seconds(start)),
                    end: Some(seconds(end)),
                    ..rest.clone()
                });
            }
        }
        for (i, m) in l.drive.speech.iter().enumerate() {
            if m.shape == "closed" {
                continue;
            }
            let mut shape = part(
                &format!("sound{}", i + 1),
                None,
                m.shape,
                [0., 19.],
                [36., 24.],
                0.,
            );
            shape.start = Some(seconds(m.start));
            shape.end = Some(seconds(m.end));
            result.push(shape);
        }
    }
    if !l.drive.mouth.is_empty() {
        let mut mouth = part("mouth", None, "speech", [0., 19.], [32., 22.], 0.);
        mouth.scale = Some(0.22);
        mouth.keys = l.drive.mouth.clone();
        result.push(mouth);
    }
}
pub(super) fn faces(l: &Layer, duration: u64) -> Result<Vec<Layer>> {
    ensure!(l.expressions.len() <= 128, "maximum 128 expression changes");
    let mut previous = l.expression.as_deref().unwrap_or("happy");
    let mut start = 0;
    let mut result = vec![];
    let speaking = !l.drive.mouth.is_empty() || !l.drive.speech.is_empty();
    let tracking = !l.drive.gaze.is_empty();
    if tracking || speaking {
        let mut eyes = group();
        eyes.id = Some("eyes".into());
        for (i, &p) in l.drive.gaze.iter().enumerate() {
            if i == 0 {
                eyes.center = Some(p);
            } else {
                eyes.keys.push(Key {
                    at: seconds(duration) * i as f64 / (l.drive.gaze.len() - 1) as f64,
                    center: Some(p),
                    ease: Some("linear".into()),
                    ..Default::default()
                });
            }
        }
        result.push(eyes);
    }
    speech(l, &mut result);
    for i in 0..=l.expressions.len() {
        let next = l.expressions.get(i);
        let end = match next {
            Some(e) => ms(e.at)?,
            None => duration,
        };
        ensure!(
            end > start && end <= duration,
            "expression changes must increase inside visible time"
        );

        let mut image = part(
            &format!("look{}", i + 1),
            None,
            previous,
            [0., 0.],
            [160., 80.],
            0.,
        );
        if let Some(alias) = previous.strip_prefix("asset:") {
            ensure!(
                !tracking && !speaking,
                "use built-in expressions with lookAt or voice"
            );
            image.asset = Some(aiv_language::id(alias)?);
        } else {
            ensure!(FACES.contains(&previous), "unknown expression {previous}");
        }
        image.start = Some(seconds(start));
        image.end = Some(seconds(end));
        if tracking || speaking {
            if !speaking {
                let mut lips = image.clone();
                lips.id = Some(format!("lips{}", i + 1));
                lips.asset = Some(format!("AivBot_lips_{previous}"));
                result.push(lips);
            }
            image.asset = Some(format!("AivBot_eyes_{previous}"));
            image.parent = Some("eyes".into());
        }
        result.push(image);
        start = end;
        if let Some(e) = next {
            previous = &e.name;
        }
    }
    Ok(result)
}

// Gesture timings are fractions of the visible interval.
fn turn(l: &mut Layer, duration: u64, angles: &[f64]) {
    l.rotation = Some(angles[0]);
    for (i, &angle) in angles.iter().enumerate().skip(1) {
        l.keys.push(Key {
            at: seconds(duration) * i as f64 / (angles.len() - 1) as f64,
            rotation: Some(angle),
            ..Default::default()
        });
    }
}
pub(super) fn parts(l: &Layer, duration: u64) -> Result<Vec<Layer>> {
    let action = l.action.as_deref().unwrap_or("idle");
    ensure!(
        matches!(action, "idle" | "wave" | "nod" | "walk"),
        "choose idle, wave, nod or walk"
    );
    ensure!(duration >= 16, "character needs at least 16 ms");
    let mut parts = vec![];
    let strides = l.drive.strides;
    for (index, (side, sign)) in [("left", -1.), ("right", 1.)].into_iter().enumerate() {
        let arm = format!("{side}Arm");
        let fore = format!("{side}Forearm");
        let mut upper = part(&arm, None, "link", [sign * 62., -26.], [48., 96.], -30.);
        let mut lower = part(&fore, Some(&arm), "link", [0., 60.], [48., 96.], -30.);
        upper.rotation = Some(-sign * 20.);
        lower.rotation = Some(sign * 12.);
        let arm_keys = &l.drive.arms[index];
        if !arm_keys.is_empty() {
            for (j, limb) in [&mut upper, &mut lower].into_iter().enumerate() {
                let angles = arm_keys.iter().map(|a| a[j]).collect::<Vec<_>>();
                turn(limb, duration, &angles);
                for k in &mut limb.keys {
                    k.ease = Some("linear".into());
                }
            }
        } else if strides > 0 {
            let angles = (0..=strides * 4)
                .map(|i| -sign * (24. + [0., 18., 0., -18.][i % 4]))
                .collect::<Vec<_>>();
            turn(&mut upper, duration, &angles);
        } else if action == "wave" && sign > 0. {
            turn(
                &mut upper,
                duration,
                &[-20., -82., -92., -82., -92., -82., -20.],
            );
            turn(
                &mut lower,
                duration,
                &[12., -56., -99., -48., -99., -56., 12.],
            );
        } else if action == "walk" {
            turn(
                &mut upper,
                duration,
                &[
                    -20. * sign,
                    -54. * sign,
                    -20. * sign,
                    -5. * sign,
                    -20. * sign,
                ],
            );
        }
        parts.extend([
            upper,
            lower,
            part(
                &format!("{side}Hand"),
                Some(&fore),
                "hand",
                [0., 76.],
                [60., 56.],
                0.,
            ),
        ]);
        let leg = format!("{side}Leg");
        let mut thigh = part(&leg, None, "link", [sign * 33., 49.], [48., 96.], -30.);
        let mut shoe = part(
            &format!("{side}Foot"),
            Some(&leg),
            "shoe",
            [sign * 6., 69.],
            [72., 44.],
            0.,
        );
        if strides > 0 {
            let angles = (0..=strides * 4)
                .map(|i| sign * [0., 24., 0., -24.][i % 4])
                .collect::<Vec<_>>();
            turn(&mut thigh, duration, &angles);
            turn(
                &mut shoe,
                duration,
                &angles.iter().map(|a| -a).collect::<Vec<_>>(),
            );
            for (i, k) in thigh.keys.iter_mut().enumerate() {
                let lift = if (i + 1) % 4 == index * 2 { 12. } else { 0. };
                k.center = Some([sign * 33., 49. - lift]);
            }
            thigh.keys.last_mut().unwrap().center = thigh.center;
        } else if action == "walk" {
            let a = sign * 22.;
            turn(&mut thigh, duration, &[a, -a, a, -a, a]);
            turn(&mut shoe, duration, &[-a, a, -a, a, -a]);
        }
        parts.extend([thigh, shoe]);
    }
    let mut head = part("head", None, "head", [0., -49.], [220., 184.], 77.);
    turn(
        &mut head,
        duration,
        match action {
            "nod" => &[0., -4., 3., -4., 3., 0.],
            "wave" => &[0., -9., -5., -9., 0.],
            _ => &[-3., 3., -3.],
        },
    );
    if action == "nod" {
        for (key, y) in head.keys.iter_mut().zip([-32., -52., -32., -52., -49.]) {
            key.center = Some([0., y]);
        }
    }
    let mut face_drive = motion::Drive {
        mouth: l.drive.mouth.clone(),
        speech: l.drive.speech.clone(),
        turns: l.drive.turns.clone(),
        ..Default::default()
    };
    // Convert the target to head space so a nod or tilt doesn't steer the gaze.
    for (i, [x, y]) in l.drive.gaze.iter().copied().enumerate() {
        let t = seconds(duration) * i as f64 / (l.drive.gaze.len() - 1) as f64;
        let mut angle = head.rotation.unwrap_or_default();
        let mut top = -49.;
        let mut last = 0.;
        for k in &head.keys {
            let u = ((t - last) / (k.at - last)).clamp(0., 1.);
            let f = u * u * (3. - 2. * u);
            angle += (k.rotation.unwrap() - angle) * f;
            top += (k.center.unwrap_or([0., top])[1] - top) * f;
            if t <= k.at {
                break;
            }
            last = k.at;
        }
        let (s, c) = angle.to_radians().sin_cos();
        let dx = x * c + (y - top) * s;
        let dy = (y - top) * c - x * s + 71.;
        let d = dx.hypot(dy).max(65.);
        face_drive.gaze.push([11. * dx / d, 7. * dy / d]);
    }
    parts.extend([
        part("body", None, "body", [0., 0.], [130., 126.], 0.),
        head,
        Layer {
            id: Some("face".into()),
            kind: "face".into(),
            parent: Some("head".into()),
            center: Some([0., -64.]),
            drive: face_drive,
            facial: l.facial.clone(),
            expression: l.expression.clone(),
            expressions: l.expressions.clone(),
            ..Default::default()
        },
    ]);
    direction::direct(l, &mut parts, duration)?;
    if l.natural {
        natural(l, &mut parts, duration);
    }
    Ok(parts)
}

// Move the upper body together. Keep planted feet and solved hand targets
// in their original coordinate system so secondary motion cannot move a grip.
fn natural(l: &Layer, parts: &mut Vec<Layer>, duration: u64) {
    use std::f64::consts::TAU;
    let mut torso = Layer {
        id: Some("torsoMotion".into()),
        kind: "group".into(),
        center: Some([0.; 2]),
        ..Default::default()
    };
    let strides = l.drive.strides;
    let n = if !l.drive.walks.is_empty() {
        duration.div_ceil(50).min(128)
    } else if strides > 0 {
        (strides * 8).min(128) as u64
    } else {
        duration.div_ceil(180).min(128)
    };
    for i in 1..=n {
        let t = i as f64 / n as f64;
        let breath = TAU * t * duration as f64 / 3400.;
        let at = t * duration as f64;
        let gait = if l.drive.walks.is_empty() {
            TAU * t * strides as f64
        } else {
            l.drive
                .walks
                .iter()
                .find(|&&(a, b, _)| at >= a as f64 && at <= b as f64)
                .map_or(0., |&(a, b, n)| {
                    TAU * (at - a as f64) / (b - a) as f64 * n as f64
                })
        };
        let shift = 2.2 * (breath * 0.57).sin() + 3. * gait.sin();
        let lift = 2.6 * breath.sin() + 4. * (1. - (2. * gait).cos());
        torso.keys.push(Key {
            at: seconds(duration) * t,
            center: Some([shift, -lift]),
            rotation: Some(-0.45 * shift),
            ..Default::default()
        });
    }
    for part in parts.iter_mut().filter(|p| p.parent.is_none()) {
        let attach = match part.id.as_deref() {
            Some("leftArm") => l.drive.arms[0].is_empty() && l.drive.grabs[0].is_empty(),
            Some("rightArm") => l.drive.arms[1].is_empty() && l.drive.grabs[1].is_empty(),
            Some("head" | "body" | "neck") => true,
            _ => false,
        };
        if attach {
            part.parent = torso.id.clone();
        }
    }
    parts.insert(0, torso);
}
