//! Build room artwork behind the actors. Keep walk targets as ordinary props
//! so the same navigation pass can solve both generated and authored stages.
use super::*;
use Landscape::*;

fn plane(
    id: &str,
    body: String,
    size: [f64; 2],
    depth: i32,
    art: &mut rig::human::Artwork,
) -> Layer {
    let svg =
        format!("<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 1280 720'>{body}</svg>");
    let alias = format!("Room_{}", &aiv_container::hash(svg.as_bytes())[..32]);
    art.entry(alias.clone()).or_insert(svg);
    Layer {
        id: Some(id.into()),
        kind: "image".into(),
        size: Some(size),
        center: Some(size.map(|v| v / 2.)),
        asset: Some(alias),
        depth,
        ..Default::default()
    }
}

fn view(e: &Environment) -> String {
    let (sky, orb, far, near, light) = match e.time {
        Time::Day => ("#8AD3E2", "#FFF6CD", "#72B5B6", "#38898A", "#C1E9DA"),
        Time::Sunset => ("#F9A06D", "#FFF0B3", "#C37074", "#694C70", "#FFDC8B"),
        Time::Night => ("#202A58", "#FFF8DB", "#394779", "#151E42", "#FFCF74"),
    };
    let mut rng = Random(e.seed);
    let mut svg = format!(
        "<rect width='1280' height='720' fill='{sky}'/><circle cx='754' cy='176' r='45' fill='{orb}'/>"
    );
    if matches!(e.time, Time::Night) {
        let mut stars = Random(e.seed ^ 902);
        for _ in 0..30 {
            let x = 402 + (stars.next() * 467.) as i32;
            let y = 92 + (stars.next() * 153.) as i32;
            write!(svg, "<circle cx='{x}' cy='{y}' r='2' fill='{orb}'/>").unwrap();
        }
    } else {
        write!(svg,"<path d='M404 175Q420 149 458 154Q497 97 537 152Q570 145 587 175ZM610 210Q625 192 649 197Q671 160 707 210Z' fill='{orb}' opacity='.65'/>").unwrap();
    }
    write!(
        svg,
        "<path d='M370 297L505 191L610 279L681 225L761 274L900 196V420H370Z' fill='{far}'/>"
    )
    .unwrap();
    for i in 0..10 {
        let x = 385 + 51 * i;
        let y = 257 + (rng.next() * 72.) as i32;
        write!(svg,"<g transform='translate({x} {y})'><rect width='52' height='135' fill='{near}'/><path d='M8 12h9v12H8zM30 12h9v12h-9zM8 39h9v12H8zM30 39h9v12h-9z' fill='{light}'/></g>").unwrap();
    }
    svg
}

fn furnishings(e: &Environment, accent: &str, wood: &str, ink: &str, paper: &str) -> String {
    let mut svg = String::new();
    match e.landscape {
        Library => {
            let mut rng = Random(e.seed);
            write!(svg,"<rect x='34' y='92' width='291' height='422' rx='12' fill='{wood}'/><rect x='48' y='108' width='263' height='395' fill='{ink}'/>").unwrap();
            for j in 0..4 {
                let y = 191 + 98 * j;
                for i in 0..12 {
                    let h = 42 + (rng.next() * 38.) as i32;
                    let x = 55 + 21 * i;
                    let color = [accent, paper, "#529894", "#DFAA57", "#99526A"]
                        [(rng.next() * 5.) as usize];
                    write!(svg,"<g transform='translate({x} {})'><rect width='18' height='{h}' rx='2' fill='{color}'/><rect y='9' width='18' height='4' fill='{paper}' opacity='.6'/></g>",y-h).unwrap();
                }
                write!(
                    svg,
                    "<rect x='43' y='{y}' width='273' height='12' fill='{wood}'/>"
                )
                .unwrap();
            }
        }
        Classroom => {
            write!(svg,"<rect x='28' y='114' width='308' height='256' rx='9' fill='{wood}'/><rect x='40' y='126' width='284' height='232' fill='#204F4D'/><g stroke='{paper}' stroke-width='5' fill='none' stroke-linejoin='round'><path d='M70 278L124 177L183 278Z M206 186H286V266H206Z M206 186L286 266M206 266L286 186'/><circle cx='126' cy='243' r='31'/></g><rect x='65' y='346' width='45' height='10' fill='{paper}'/><rect x='147' y='326' width='67' height='30' fill='{accent}'/>").unwrap();
        }
        Cafe => {
            write!(svg,"<rect x='40' y='99' width='273' height='213' rx='18' fill='{ink}'/><path fill='{paper}' d='M100 205H221V221Q221 266 162 266Q100 266 100 221Z'/><g fill='none' stroke='{paper}' stroke-width='10' stroke-linecap='round'><path d='M220 214C268 196 260 251 211 245M95 280H243M141 182C159 162 119 163 144 135M180 182C201 153 159 159 184 127'/></g><rect x='16' y='431' width='329' height='94' fill='{wood}'/><rect x='8' y='418' width='345' height='21' rx='7' fill='{ink}'/>").unwrap();
            for x in [62, 132, 202, 272] {
                write!(svg,"<rect x='{x}' y='355' width='42' height='63' rx='10' fill='{paper}'/><rect x='{x}' y='349' width='42' height='12' rx='4' fill='{accent}'/>").unwrap();
            }
        }
        Lounge => {
            write!(svg,"<rect x='75' y='93' width='215' height='200' rx='5' fill='{paper}'/><rect x='90' y='108' width='185' height='170' fill='{accent}'/><circle cx='212' cy='163' r='33' fill='#FFD98D'/><path d='M90 270L145 175L208 248L240 216L275 258V278H90Z' fill='{ink}'/><rect x='40' y='347' width='296' height='160' rx='40' fill='{accent}'/><rect x='63' y='387' width='245' height='92' rx='15' fill='{paper}' opacity='.34'/><path fill='{paper}' d='M80 402L126 356L173 402L126 448Z'/><rect x='23' y='448' width='330' height='89' rx='28' fill='{wood}'/>").unwrap();
        }
        _ => unreachable!(),
    }
    svg
}

pub(super) fn build(
    s: &Scene,
    e: &Environment,
    size: [f64; 2],
    palette: Option<Palette>,
    art: &mut rig::human::Artwork,
    out: &mut Vec<Layer>,
) -> Result<()> {
    let [w, h] = size;
    let [ink, paper, accent, wood] = palette.map(Palette::colors).unwrap_or(match e.landscape {
        Cafe => ["#382735", "#FFF0CC", "#B8493E", "#935640"],
        Library => ["#282A43", "#FFF1D4", "#D46548", "#8C4938"],
        Classroom => ["#233D4C", "#FFF1C8", "#EAA638", "#AC6941"],
        Lounge => ["#353352", "#FFF0CB", "#C5656C", "#72516C"],
        _ => unreachable!(),
    });
    let (wall, floor, trim) = match e.time {
        Time::Day => ("#EBDABB", "#CF9163", "#518982"),
        Time::Sunset => ("#E5A477", "#B56C51", "#804655"),
        Time::Night => ("#444168", "#63435A", "#282944"),
    };
    out.push(plane("roomView", view(e), size, -1002, art));
    // The opening is transparent, so outdoor weather stays behind the glass.
    let base=format!("<path fill='{wall}' fill-rule='evenodd' d='M0 0H1280V720H0ZM390 90H890V385H390Z'/>
    <path fill='{trim}' d='M0 0H1280V28H0ZM0 409H1280V540H0Z'/>
    <rect y='519' width='1280' height='24' fill='{ink}'/>
    <rect y='543' width='1280' height='177' fill='{floor}'/>
    <path fill='none' stroke='{ink}' stroke-width='3' opacity='.22' d='M0 573H1280M0 621H1280M0 686H1280M145 543L12 720M397 543L331 720M640 543V720M884 543L950 720M1130 543L1260 720'/>
    <ellipse cx='640' cy='608' rx='442' ry='73' fill='{ink}' opacity='.32'/><ellipse cx='640' cy='601' rx='442' ry='73' fill='{accent}'/><ellipse cx='640' cy='601' rx='416' ry='61' fill='none' stroke='{paper}' stroke-width='5' opacity='.62'/>
    <rect x='384' y='84' width='512' height='307' fill='none' stroke='{wood}' stroke-width='20'/>
    <path d='M390 207H890M559 90V385M724 90V385' fill='none' stroke='{paper}' stroke-width='10'/>
    <rect x='363' y='380' width='554' height='22' rx='5' fill='{paper}'/>");
    for (dark, prior) in [(s.lights_off, false), (!s.lights_off, true)] {
        if prior && s.lights_at.is_none() {
            continue;
        }
        let mut shell = base.clone();
        for x in [370, 910] {
            if dark {
                write!(shell,"<g transform='translate({x} 0)'><rect x='-3' width='6' height='115' fill='{ink}'/><circle cy='138' r='21' fill='#787C9A'/><path fill='{ink}' d='M-54 133Q-44 81 0 81Q44 81 54 133Z'/></g>").unwrap();
                continue;
            }
            write!(shell,"<g transform='translate({x} 0)'><rect x='-3' width='6' height='115' fill='{ink}'/><circle cy='134' r='78' fill='#FFD977' opacity='.14'/><circle cy='138' r='21' fill='#FFECAB'/><path fill='{ink}' d='M-54 133Q-44 81 0 81Q44 81 54 133Z'/><rect x='-55' y='129' width='110' height='7' rx='3' fill='#FFCA69'/></g>").unwrap();
        }
        shell.push_str(&furnishings(e, accent, wood, ink, paper));
        let mut walls = plane(
            if prior {
                "roomWallsBefore"
            } else {
                "roomWalls"
            },
            shell,
            size,
            -1000,
            art,
        );
        let (start, end) = if prior {
            (None, s.lights_at)
        } else {
            (s.lights_at, None)
        };
        walls.start = start;
        walls.end = end;
        out.push(walls);
        if dark {
            out.push(Layer {
                start,
                end,
                id: Some("roomDim".into()),
                kind: "rect".into(),
                depth: 100,
                center: Some([w / 2., h / 2.]),
                size: Some([w * 2., h * 2.]),
                color: Some("#08143A".into()),
                opacity: Some(0.46),
                fixed: true,
                ..Default::default()
            });
        }
    }
    if s.custom_furniture {
        return Ok(());
    }
    let floor = s.floor.unwrap_or(h * 0.83);
    let target = |id: &str| s.layers.iter().find(|l| l.go_to.as_deref() == Some(id));
    let mut prop = |id: &str, kind: props::Kind, x: f64, width: f64, height: f64| {
        out.push(Layer {
            id: Some(id.into()),
            kind: "prop".into(),
            prop: Some(kind),
            size: Some([width, height]),
            center: Some([x, floor - height / 2.]),
            depth: -990,
            ..Default::default()
        });
    };
    let unit = (h / 720.).min(w / 1120.);
    prop(
        "roomDoor",
        props::Kind::Door,
        0.87 * w,
        202. * unit,
        410. * unit,
    );
    let crowded = s.layers.iter().filter(|l| l.kind == "character").count() >= 3;
    if !crowded || target("roomTable").is_some() {
        prop(
            "roomTable",
            props::Kind::Table,
            0.136 * w,
            216. * unit,
            130. * unit,
        );
    }
    if let Some(actor) = target("roomSeat") {
        ensure!(
            s.layers
                .iter()
                .filter(|l| l.go_to.as_deref() == Some("roomSeat"))
                .count()
                == 1,
            "roomSeat needs one occupant"
        );
        let scale = actor.scale.unwrap_or(1.);
        prop(
            "roomSeat",
            props::Kind::Chair,
            0.32 * w,
            104. * scale,
            135. * scale,
        );
    } else if !crowded {
        // Keep the floor clear of the approach to the table and Cast seats.
        out.push(Layer {
            id: Some("roomPlant".into()),
            kind: "prop".into(),
            prop: Some(props::Kind::Planter),
            center: Some([0.136 * w - 52. * unit, floor - 164. * unit]),
            size: Some([72. * unit, 68. * unit]),
            depth: -989,
            ..Default::default()
        });
    }
    Ok(())
}
