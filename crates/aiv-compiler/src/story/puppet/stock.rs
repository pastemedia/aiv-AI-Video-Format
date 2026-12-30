use super::*;

pub(super) const NAMES: [&str; 4] = ["cat", "dog", "van", "windmill"];

fn joint(id: &str, center: Point, size: Point, pivot: Point, body: String) -> Joint {
    Joint {
        layer: Layer {
            id: Some(id.into()),
            kind: "image".into(),
            size: Some(size),
            pivot: Some(pivot),
            center: Some(center),
            ..Default::default()
        },
        svg: Some(format!(
            "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 {} {}'>{body}</svg>",
            size[0], size[1]
        )),
        motion: infer(id),
    }
}

pub(super) fn parts(base: &str, palette: illustration::Palette) -> Result<Vec<Joint>> {
    let [ink, paper, accent, water] = palette.colors();
    let middle = [0., 0.];
    Ok(match base {
        "cat" | "dog" => {
            let cat = base == "cat";
            let fur = if cat { accent } else { "#C57A42" };
            let leg = |id, x, fill| {
                joint(
                    id,
                    [x, 17.],
                    [36., 74.],
                    [0., -24.],
                    format!(
                        "<path fill='{fill}' d='M3 12Q13 -6 28 9L25 54Q41 57 34 70H7Z'/><path fill='{paper}' d='M7 60L25 54Q41 57 34 70H7Z'/>"
                    ),
                )
            };
            let ears = if cat {
                format!(
                    "<path fill='{fur}' d='M10 62L12 4L54 31L98 3L105 65Z'/><path fill='{paper}' d='M19 39L19 17L41 32ZM75 30L92 16L93 42Z'/>"
                )
            } else {
                format!(
                    "<path fill='{ink}' d='M19 31Q-6 35 6 82L38 57ZM83 32Q112 15 111 80L89 65Z'/>"
                )
            };
            let cheeks = if cat {
                format!(
                    "<path d='M13 72L1 69M18 79L4 82M95 72L110 69M95 81L109 84' stroke='{ink}' stroke-width='3'/>"
                )
            } else {
                format!(
                    "<path fill='{ink}' d='M40 28Q4 42 16 93Q47 89 40 28Z'/><path fill='{accent}' d='M65 83V99Q77 113 82 95V83Z'/>"
                )
            };
            vec![
                joint(
                    "tail",
                    [-63., -4.],
                    [96., 104.],
                    [36., 40.],
                    format!(
                        "<path d='M84 92Q23 92 22 42Q16 7 39 15' fill='none' stroke='{fur}' stroke-width='21' stroke-linecap='round'/><path d='M22 33Q17 8 39 15' fill='none' stroke='{paper}' stroke-width='21' stroke-linecap='round'/>"
                    ),
                ),
                leg("farRearLeg", -34., ink),
                leg("farFrontLeg", 46., ink),
                joint(
                    "body",
                    middle,
                    [164., 86.],
                    middle,
                    format!(
                        "<path fill='{fur}' d='M2 44Q2 5 49 6L140 1Q178 50 141 76Q92 93 23 76Q3 67 2 44Z'/><path fill='{paper}' d='M93 72Q146 44 125 6L152 14Q173 74 115 81Z'/><path fill='{ink}' opacity='.22' d='M31 8L43 39L51 6ZM60 5L72 32L80 4Z'/>"
                    ),
                ),
                leg("rearLeg", -49., fur),
                leg("frontLeg", 31., fur),
                joint(
                    "head",
                    [59., -22.],
                    [114., 108.],
                    [0., 35.],
                    format!(
                        "{ears}<path fill='{fur}' d='M11 62Q13 17 65 24Q108 25 107 68Q110 102 60 101Q9 101 11 62Z'/><ellipse cx='72' cy='78' rx='28' ry='18' fill='{paper}'/>{cheeks}<g fill='{ink}'><circle cx='48' cy='58' r='7'/><circle cx='91' cy='58' r='7'/><path d='M64 70Q73 65 82 70L73 78Z'/></g><g fill='white'><circle cx='50' cy='56' r='2'/><circle cx='93' cy='56' r='2'/></g><path d='M60 80Q67 90 73 78Q80 89 87 80' fill='none' stroke='{ink}' stroke-width='3'/>"
                    ),
                ),
            ]
        }
        "van" => {
            let wheel = |id, x| {
                joint(
                    id,
                    [x, 54.],
                    [76., 76.],
                    middle,
                    format!(
                        "<circle cx='38' cy='38' r='38' fill='{ink}'/><circle cx='38' cy='38' r='24' fill='{paper}'/><circle cx='38' cy='38' r='13' fill='{water}'/><path fill='{ink}' d='M35 15H41V23H35ZM35 53H41V61H35ZM15 35H23V41H15ZM53 35H61V41H53Z'/>"
                    ),
                )
            };
            vec![
                joint(
                    "body",
                    middle,
                    [344., 164.],
                    middle,
                    format!(
                        "<path fill='{ink}' d='M51 7H254V21H51Z'/><path fill='{paper}' d='M4 48Q4 12 48 12H252Q282 12 295 42L327 98L336 148H5Z'/><path fill='{accent}' d='M4 89H322Q338 103 337 151L6 154Z'/><path fill='{ink}' d='M24 35H110V81H24ZM123 35H207V81H123ZM223 35H271L302 81H223Z'/><path fill='{water}' d='M27 38H103L42 76H27ZM127 38H197L146 76H127ZM227 38H268L272 45L227 72Z'/><path fill='{paper}' d='M4 102H207L316 90L212 117H4Z'/><path fill='{ink}' d='M0 143H344V157H0ZM227 97H248V102H227Z'/><circle cx='320' cy='117' r='11' fill='{paper}'/>"
                    ),
                ),
                wheel("rearWheel", -102.),
                wheel("frontWheel", 104.),
            ]
        }
        "windmill" => {
            let blade = "<path d='M-5 0L-15 -113L15 -113L6 -32Z'/>";
            vec![
                joint(
                    "tower",
                    [0., 55.],
                    [140., 212.],
                    middle,
                    format!(
                        "<path fill='{paper}' d='M37 40H103L133 210H7Z'/><path fill='{accent}' d='M5 69L70 2L135 69Z'/><path fill='{ink}' d='M52 210V172Q70 152 88 172V210ZM60 95H80V118H60Z'/>"
                    ),
                ),
                joint(
                    "rotor",
                    [0., -24.],
                    [232., 232.],
                    middle,
                    format!(
                        "<g transform='translate(116 116)' fill='{ink}'>{blade}<g transform='rotate(90)'>{blade}</g><g transform='rotate(180)'>{blade}</g><g transform='rotate(270)'>{blade}</g><circle r='17' fill='{accent}'/><circle r='7' fill='{paper}'/></g>"
                    ),
                ),
            ]
        }
        _ => bail!("unknown rig {base}"),
    })
}
