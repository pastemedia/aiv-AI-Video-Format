//! A small original, front-facing SVG puppet. All angles are local joint angles.
use super::*;

const FACES: [&str; 8] = [
    "neutral",
    "happy",
    "blink",
    "surprised",
    "sad",
    "talk",
    "angry",
    "wink",
];
fn face(name: &str) -> Option<String> {
    let mouth = match name {
        "neutral" => "M72 58 H88",
        "happy" | "wink" => "M65 54 Q80 72 95 54",
        "sad" | "angry" => "M68 64 Q80 49 92 64",
        "surprised" => "M80 51 A7 8 0 1 0 80.1 51",
        "talk" => "M68 52 H92 Q90 70 80 70 Q70 70 68 52Z",
        "blink" => "M70 56 Q80 63 90 56",
        _ => return None,
    };
    let mut s = String::from("<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 160 80'>");
    for x in [42, 118] {
        if name == "blink" || (name == "wink" && x == 118) {
            s += &format!(
                "<path d='M{} 36 q10 -10 20 0' stroke='#80FFE2' stroke-width='7' stroke-linecap='round' fill='none'/>",
                x - 10
            );
        } else {
            let r = if name == "surprised" { 15 } else { 11 };
            s += &format!(
                "<ellipse cx='{x}' cy='33' rx='{r}' ry='16' fill='#86FFE2'/><circle cx='{}' cy='27' r='4' fill='white'/>",
                x - 3
            );
        }
    }
    if name == "angry" || name == "sad" {
        let d = if name == "angry" {
            "M27 8L56 17M104 17L133 8"
        } else {
            "M27 16L56 6M104 6L133 16"
        };
        s += &format!("<path d='{d}' stroke='#86FFE2' stroke-linecap='round' stroke-width='6'/>");
    }
    s += &format!(
        "<path d='{mouth}' fill='none' stroke='#86FFE2' stroke-width='6' stroke-linecap='round'/><g fill='#FC9482'><ellipse cx='25' cy='55' rx='9' ry='4'/><ellipse cx='135' cy='55' rx='9' ry='4'/></g></svg>"
    );
    Some(s)
}
pub(in crate::story) fn asset(alias: &str) -> Option<String> {
    let (size, body) = match alias.strip_prefix("AivBot_")? {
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
        other => return face(other),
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

pub(super) fn faces(l: &Layer, duration: u64) -> Result<Vec<Layer>> {
    ensure!(l.expressions.len() <= 128, "maximum 128 expression changes");
    let mut previous = l.expression.as_deref().unwrap_or("happy");
    let mut start = 0;
    let mut result = vec![];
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
            image.asset = Some(aiv_language::id(alias)?);
        } else {
            ensure!(FACES.contains(&previous), "unknown expression {previous}");
        }
        image.start = Some(seconds(start));
        image.end = Some(seconds(end));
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
    for (side, sign) in [("left", -1.), ("right", 1.)] {
        let arm = format!("{side}Arm");
        let fore = format!("{side}Forearm");
        let mut upper = part(&arm, None, "link", [sign * 62., -26.], [48., 96.], -30.);
        let mut lower = part(&fore, Some(&arm), "link", [0., 60.], [48., 96.], -30.);
        upper.rotation = Some(-sign * 20.);
        lower.rotation = Some(sign * 12.);
        if action == "wave" && sign > 0. {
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
        if action == "walk" {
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
    parts.extend([
        part("body", None, "body", [0., 0.], [130., 126.], 0.),
        head,
        Layer {
            id: Some("face".into()),
            kind: "face".into(),
            parent: Some("head".into()),
            center: Some([0., -64.]),
            expression: l.expression.clone(),
            expressions: l.expressions.clone(),
            ..Default::default()
        },
    ]);
    Ok(parts)
}
