//! Three depth planes in a shared 1280 by 720 illustration coordinate system.
use super::*;

pub(super) fn draw(
    [w, h]: [f64; 2],
    camera: bool,
    palette: Palette,
    env: &Environment,
    out: &mut Vec<Layer>,
    artwork: &mut rig::human::Artwork,
) {
    // Star placement must not change the shoreline between day and night.
    let mut rng = Random(env.seed);
    let night = matches!(env.time, Time::Night);
    let [ink, paper, accent, water] = palette.colors();
    let mut plane = |body: String, depth: f64| {
        let svg =
            format!("<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 1280 720'>{body}</svg>");
        let alias = format!("Harbor_{}", &aiv_container::hash(svg.as_bytes())[..32]);
        artwork.entry(alias.clone()).or_insert(svg);
        out.push(Layer {
            kind: "image".into(),
            asset: Some(alias),
            size: Some([w, h]),
            center: Some([w / 2., h / 2.]),
            parallax: camera.then_some(depth),
            ..Default::default()
        });
    };
    let mut coast=format!("<g fill='{paper}' opacity='.45'>
    <path d='M0 156Q64 151 107 129Q158 108 222 132Q238 139 307 142L365 156Z'/>
    <path d='M518 113Q594 108 656 87Q702 75 755 99L885 113Z'/></g>
    <path fill='{water}' opacity='.58' d='M0 307L114 244L231 286L370 228L537 302L761 246L830 273L1015 212L1280 303V450H0Z'/>
    <path fill='{ink}' opacity='.54' d='M0 253L132 273L278 336L493 302L682 359L841 307L991 332L1167 261L1280 239V426H0Z'/>
    <g stroke='{ink}' stroke-width='4' stroke-linecap='round' fill='none'>
    <path d='M352 127Q369 126 380 140Q389 122 410 120M413 158Q425 156 434 167Q443 151 459 151M472 105Q486 104 497 117Q505 103 524 101'/></g>");
    let window = if night { paper } else { ink };
    for j in 0..10 {
        let x = 16 + j * 47;
        let y = 306 + (rng.next() * 46.) as i32;
        let color = if night {
            ink
        } else if j % 3 == 0 {
            accent
        } else {
            paper
        };
        write!(coast,"<g transform='translate({x} {y})'><rect width='46' height='72' fill='{color}'/><path fill='{ink}' d='M-4 0L19 -21L49 0Z'/><path fill='{window}' d='M6 10H15V23H6ZM29 10H38V23H29Z'/></g>").unwrap();
    }
    plane(coast, 0.12);
    let mut sea=format!("<path fill='{water}' d='M0 367H1280V720H0Z'/>
    <path fill='{ink}' d='M815 390L930 366L994 318L1113 297L1280 328V398Z'/>
    <g transform='translate(1085 130)'>
    <path fill='{paper}' d='M-22 38H22L43 200H-43Z'/>
    <path fill='{accent}' d='M-25 64H25L29 97H-29ZM-34 135H34L39 168H-39Z'/>
    <path fill='{ink}' opacity='.2' d='M6 38H22L43 200H9Z'/>
    <path fill='{ink}' d='M-34 47H34V37H-34ZM-24 37V5L0 -15L24 5V37ZM-7 112H7V125H-7ZM-10 200V184Q0 172 10 184V200Z'/>
    <rect x='-16' y='9' width='32' height='22' fill='{paper}'/>
    <circle cx='0' cy='20' r='7' fill='{accent}'/></g>
    <g transform='translate(130 428)'><path fill='{paper}' d='M0 -118V-14H-61Z'/><path fill='{accent}' d='M7 -91L58 -14H7Z'/><path fill='{ink}' d='M-76 -9H74L49 10H-54Z'/></g>");
    for i in 0..54 {
        let x = (rng.next() * 1280.) as i32;
        let y = 392 + (rng.next() * 130.) as i32;
        let length = 18 + (rng.next() * 86.) as i32;
        let color = if i % 4 == 0 { ink } else { paper };
        write!(
            sea,
            "<path fill='{color}' opacity='.47' d='M{x} {y}l{length} 1l-12 4Z'/>"
        )
        .unwrap();
    }
    if night {
        write!(sea,"<path fill='{ink}' opacity='.56' d='M0 367H1280V720H0Z'/><path fill='{paper}' opacity='.22' d='M1075 143L405 201L492 324L1075 157Z'/><circle fill='{paper}' opacity='.18' cx='1085' cy='150' r='49'/><circle fill='{paper}' opacity='.29' cx='1085' cy='150' r='31'/><path fill='{paper}' opacity='.65' d='M1046 412H1127L1116 416H1058ZM1029 429H1121L1116 433H1011ZM1054 449H1162L1151 454H1040ZM999 475H1134L1124 479H1010ZM1037 501H1168L1150 507H1042Z'/>").unwrap();
    }
    plane(sea, 0.26);
    let mut pier = format!(
        "<path fill='{ink}' d='M0 522H1280V720H0Z'/><path fill='{accent}' d='M0 522H1280V532H0Z'/><path fill='{paper}' opacity='.21' d='M0 532H1280V720H0Z'/><path fill='none' stroke='{ink}' stroke-width='5' d='M0 561H1280M0 613H1280M0 684H1280'/>"
    );
    for i in -6..=6 {
        let x = 640 + i * 116;
        write!(
            pier,
            "<path stroke='{ink}' stroke-width='3' fill='none' d='M{x} 532l{} 188'/>",
            i * 52
        )
        .unwrap();
    }
    plane(pier, 0.45);
}
