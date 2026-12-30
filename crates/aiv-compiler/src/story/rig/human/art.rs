use super::*;

fn hair_shapes(s: &Style) -> (&'static str, &'static str) {
    let back = match s.hair {
        Hair::Bob => {
            "<path d='M15 137 Q5 94 15 51 Q22 4 80 4 Q141 4 146 61 L151 135 Q128 150 80 142 Q26 148 15 137Z'/>"
        }
        Hair::Bun => {
            "<circle cx='109' cy='25' r='25'/><path d='M90 29Q107 16 130 39' stroke='#F6BB51' stroke-width='7' fill='none'/>"
        }
        Hair::Curls => "<circle cx='31' cy='60' r='26'/><circle cx='131' cy='60' r='23'/>",
        Hair::Puffs => {
            "<circle cx='26' cy='32' r='26'/><circle cx='134' cy='32' r='26'/><path d='M14 53Q24 44 40 49M120 49Q136 44 146 53' fill='none' stroke='#FFB53C' stroke-width='6'/>"
        }
        Hair::Braids => {
            "<path d='M11 75Q3 95 13 108Q1 120 14 133L6 155L28 151L22 132Q34 119 22 108L29 76ZM149 75Q157 95 147 108Q159 120 146 133L154 155L132 151L138 132Q126 119 138 108L131 76Z'/><path d='M7 135H25M135 135H153' stroke='#FFB53C' stroke-width='6'/>"
        }
        Hair::Waves => {
            "<path d='M20 47Q-6 60 8 91Q-4 111 17 128Q16 151 49 145H112Q145 151 143 128Q164 111 152 91Q166 60 140 47Z'/>"
        }
        Hair::Buzz | Hair::Crop | Hair::Ponytail | Hair::Quiff => "",
    };
    let fringe = match s.hair {
        Hair::Buzz => {
            "<path d='M20 76Q16 14 80 12Q144 14 140 76L127 55L119 35Q80 29 41 35L33 55Z'/>"
        }
        Hair::Braids => {
            "<path d='M13 85Q4 11 80 8Q156 11 147 85Q92 67 80 30Q68 67 13 85Z'/><path d='M80 13V33' stroke='#FFFFFF' opacity='.25' stroke-width='3'/>"
        }
        Hair::Waves => {
            "<path d='M16 86Q-6 47 24 37Q28 4 71 9Q119 -9 132 29Q160 31 145 82Q123 70 111 42Q94 62 68 54Q46 73 33 61Z'/><path d='M33 36Q38 15 74 21Q53 23 33 36Z' fill='#FFFFFF' opacity='.23'/>"
        }
        Hair::Puffs => {
            "<path d='M17 81Q7 26 80 17Q150 24 143 81L128 67Q94 60 80 33Q66 60 32 67Z'/>"
        }
        Hair::Quiff => {
            "<path d='M18 84Q6 32 41 24Q79 -2 129 5L114 19L147 14Q146 52 109 53Q56 46 32 58L25 84Z'/><path d='M41 35Q65 17 107 15Q81 32 41 35Z' fill='#FFFFFF' opacity='.18'/>"
        }
        Hair::Bob => {
            "<path d='M16 85Q9 8 78 8Q145 7 144 86L125 66L118 36L109 59L66 56L60 40L55 56L30 61L29 83Z'/>"
        }
        Hair::Bun | Hair::Ponytail => {
            "<path d='M17 81Q5 18 68 12Q144 2 144 82Q114 65 102 38Q73 63 28 66L25 83Z'/>"
        }
        Hair::Crop => {
            "<path d='M20 86L13 47L22 44L17 21L43 25Q74 -1 109 16L131 9L129 26Q155 47 136 86L123 49Q87 66 54 45L33 58L28 85Z'/>"
        }
        Hair::Curls => {
            "<circle cx='30' cy='45' r='21'/><circle cx='51' cy='30' r='25'/><circle cx='85' cy='30' r='29'/><circle cx='117' cy='34' r='25'/><circle cx='135' cy='54' r='17'/>"
        }
    };
    (back, fringe)
}
pub(super) fn head(s: &Style) -> String {
    let (back, fringe) = hair_shapes(s);
    let skin = &s.skin;
    let hair = &s.hair_color;
    let features = match s.age {
        Age::Adult => "",
        Age::Child => {
            "<g fill='#ED694B' opacity='.38'><ellipse cx='46' cy='105' rx='12' ry='6'/><ellipse cx='114' cy='105' rx='12' ry='6'/></g>"
        }
        Age::Senior => {
            "<path d='M23 59L39 53L27 88ZM137 59L121 53L133 88Z' fill='#EFE7DA'/><path d='M32 94L41 97M128 94L119 97M57 106Q50 111 51 117M103 106Q110 111 109 117' fill='none' stroke='#744238' opacity='.53' stroke-width='2'/>"
        }
    };
    let jewels=s.earrings.as_ref().map(|c|format!("<g fill='{c}'><circle cx='19' cy='105' r='6'/><circle cx='141' cy='105' r='6'/></g>")).unwrap_or_default();
    format!("<g fill='{hair}'>{back}<ellipse cx='80' cy='72' rx='63' ry='60'/></g>
    <g fill='{skin}'><circle cx='24' cy='93' r='13'/><circle cx='136' cy='93' r='13'/>
    <path d='M25 74Q25 23 80 23Q135 23 135 74L132 104Q126 143 80 145Q34 143 28 104Z'/></g>
    <path d='M79 82L75 92Q75 95 82 94' fill='none' stroke='#9E503F' stroke-width='2.5' opacity='.55' stroke-linecap='round'/>
    <g fill='{hair}'>{fringe}</g>{features}{jewels}")
}
pub(super) fn body(s: &Style) -> String {
    let (skin, shirt) = (&s.skin, &s.shirt);
    let detail = match s.outfit {
        Outfit::Blazer => {
            "<path fill='#FFF1DC' d='M37 15H93L65 94Z'/><path fill='#FFB53C' d='M56 21H74L69 32L76 72L65 85L54 72L61 32Z'/><path fill='#162539' opacity='.5' d='M35 14L19 38L35 42L28 53L65 98L102 53L95 42L111 38L95 14L65 87Z'/><path fill='#FFF1DC' d='M85 76L106 69V76Z'/><circle fill='#FFB53C' cx='65' cy='108' r='4'/>"
        }
        Outfit::Sweater => {
            "<path fill='#162539' opacity='.35' d='M35 16Q65 60 95 16L85 12Q65 43 45 12ZM13 109H117V119H13Z'/><path fill='#FFF1DC' d='M11 60L29 44L47 60L65 44L83 60L101 44L119 60V72L101 56L83 72L65 56L47 72L29 56L11 72Z'/><path fill='#FFB53C' d='M21 76L29 68L37 76L29 84ZM57 76L65 68L73 76L65 84ZM93 76L101 68L109 76L101 84Z'/>"
        }
        Outfit::Tunic => {
            "<path fill='none' stroke='#FFB53C' stroke-width='5' d='M44 16Q45 32 65 39Q85 32 86 16M65 39V77M13 108H117M13 117H117'/><path fill='#FFF1DC' d='M55 80L65 69L75 80L65 91Z'/>"
        }
        Outfit::Sailor => {
            "<path d='M10 28L43 13L65 39L87 13L120 28L65 65Z' fill='#162539'/><path d='M15 26L65 57L115 26' fill='none' stroke='#FFF1DC' stroke-width='4'/><path d='M65 57L77 77L65 90L53 77Z' fill='#FFB53C'/><path d='M13 103H117V110H13Z' fill='#FFF1DC'/>"
        }
        Outfit::Overalls => {
            "<path fill='#162539' d='M25 19L39 14L45 51H85L91 14L105 19L98 51L116 92V120Q65 132 14 120V92L32 51Z'/><g fill='#FFB53C'><circle cx='39' cy='55' r='5'/><circle cx='91' cy='55' r='5'/></g><path d='M44 73H86V92L65 103L44 92Z' fill='#FFFFFF' opacity='.22'/>"
        }
        Outfit::Tee => {
            "<path d='M47 22Q65 48 83 22' stroke='#FFF1DC' stroke-width='6' fill='none'/><path d='M83 49H109V67L96 74L83 67Z' fill='#FFFFFF' opacity='.32'/>"
        }
        Outfit::Jacket => {
            "<path d='M41 14L65 38L90 14L81 126H49Z' fill='#FFF7DF'/><path d='M41 12L27 37L43 42L35 54L50 102ZM89 12L104 37L88 42L97 54L80 102Z' fill='#162539' opacity='.4'/><circle cx='99' cy='82' r='4' fill='#FFE8AE'/><circle cx='99' cy='103' r='4' fill='#FFE8AE'/>"
        }
        Outfit::Hoodie => {
            "<path d='M15 28Q-4 2 38 4H92Q134 0 115 28L65 49Z' fill='#162539' opacity='.26'/><path d='M54 38V69M76 38V62' fill='none' stroke='#FFF1D4' stroke-width='4' stroke-linecap='round'/><path d='M37 83H93L107 108H23Z' fill='#162539' opacity='.18'/>"
        }
    };
    let themed;
    let detail = if let Some(palette) = s.palette {
        let [ink, paper, accent, _] = palette.colors();
        themed = detail
            .replace("#162539", ink)
            .replace("#FFF1DC", paper)
            .replace("#FFF7DF", paper)
            .replace("#FFB53C", accent);
        &themed
    } else {
        detail
    };
    format!(
        "<path d='M8 26Q65 -2 122 26L117 120Q65 132 13 120Z' fill='{shirt}'/>
    <path d='M48 0H82V24Q65 42 48 24Z' fill='{skin}'/>{detail}"
    )
}
pub(super) fn hand(s: &Style, g: Gesture, left: bool) -> String {
    let fingers = match g {
        Gesture::Open => "M14 28L8 47M22 33L20 55M31 32L33 53M39 28L44 45M13 21L3 29",
        Gesture::Relaxed => "M16 27L14 44M24 30L24 49M32 30L32 47M39 26L39 42M13 20L8 31",
        Gesture::Point => "M15 26L12 56M21 28L24 35M31 26L33 35M39 28L40 33M14 20L8 29",
        Gesture::Peace => "M16 26L7 54M26 30L32 56M34 25L34 35M40 24L42 33M14 18L9 29",
        Gesture::Fist => "M14 24V35M23 24V38M32 24V37M40 24V34M11 17L7 28",
        Gesture::Thumbs => "M18 24V35M26 24V38M34 24V37M41 24V34M17 18L5 3",
    };
    let transform = if left {
        "translate(52 0) scale(-1 1)"
    } else {
        "translate(0 0)"
    };
    format!(
        "<g transform='{transform}' fill='{0}'><rect x='11' y='7' width='32' height='29' rx='11'/><path d='{fingers}' stroke='{0}' stroke-width='8' stroke-linecap='round' fill='none'/></g>",
        s.skin
    )
}
pub(super) fn limb(color: &str, skin: bool) -> String {
    let shade = if skin { ".09" } else { ".16" };
    format!(
        "<rect x='5' y='0' width='38' height='96' rx='19' fill='{color}'/><path d='M8 25Q12 81 33 91Q5 103 5 66V23Z' fill='#19213A' opacity='{shade}'/>"
    )
}
pub(super) fn shoe(s: &Style, left: bool) -> String {
    let transform = if left {
        "translate(72 0) scale(-1 1)"
    } else {
        "translate(0 0)"
    };
    format!(
        "<g transform='{transform}'><path d='M8 4H40Q43 15 62 19Q71 20 71 35H4Z' fill='{}'/><rect x='3' y='32' width='68' height='9' rx='4' fill='#FFF6DB'/><path d='M40 12L35 20M48 16L43 24' stroke='#FFF6DB' stroke-width='4'/></g>",
        s.shoes
    )
}

pub(super) fn hat(hat: Hat, color: &str) -> String {
    let detail = match hat {
        Hat::Cap => {
            "<path d='M21 68Q20 12 87 9Q150 8 151 64Z'/><path d='M88 10Q116 23 115 59' fill='none' stroke='white' stroke-width='3' opacity='.4'/><path d='M23 62Q104 44 173 69Q160 87 103 72L21 74Z'/><path d='M23 62Q104 44 173 69Q160 87 103 72L21 74Z' fill='#112036' opacity='.28'/><circle cx='86' cy='9' r='7'/>"
        }
        Hat::Beanie => {
            "<circle cx='87' cy='15' r='15'/><path d='M18 69Q22 14 87 14Q152 14 156 69Z'/><path d='M44 59Q45 30 79 20M70 57L85 21M107 57L91 21M132 59Q130 30 95 20' stroke='white' stroke-width='4' fill='none' opacity='.27'/><rect x='13' y='55' width='148' height='28' rx='9'/><rect x='13' y='55' width='148' height='28' rx='9' fill='#172238' opacity='.2'/><rect x='111' y='60' width='20' height='17' rx='3' fill='#FFE1A7'/>"
        }
        Hat::Beret => {
            "<path d='M23 71C-24 51 40 16 84 17L91 4L100 6L96 16Q195 7 151 61L145 75Q74 61 23 80Z'/><path d='M23 67Q74 52 151 61L145 75Q74 61 23 80Z' fill='#112036' opacity='.35'/><circle cx='43' cy='51' r='7' fill='#FFCA67'/>"
        }
    };
    format!("<g fill='{color}'>{detail}</g>")
}

// Reuse the actor's hair silhouette and paint for every angle. Draw the
// right-facing view in head coordinates and reflect it for the other side.
pub(super) fn turned_head(s: &Style, angle: i32) -> String {
    if angle == 0 {
        return head(s);
    }
    let a = angle.abs();
    let (back, fringe) = hair_shapes(s);
    let hair = &s.hair_color;
    let skin = &s.skin;
    let transform = if angle < 0 {
        "translate(160 0) scale(-1 1)"
    } else {
        "translate(0 0)"
    };
    let mut svg = format!(
        "<g transform='{transform}'><g fill='{hair}'>{back}<ellipse cx='80' cy='72' rx='63' ry='60'/></g>"
    );
    if a >= 120 {
        write!(svg,"<path fill='{skin}' d='M46 115Q80 152 114 115L108 140Q80 152 52 140Z'/><path fill='{hair}' d='M18 71Q80 26 142 71L133 116L120 110L100 135L94 127L64 136L59 124L33 121Z'/>").unwrap();
        if a < 165 {
            let x = if a == 120 { 106 } else { 120 };
            write!(svg,"<path fill='{skin}' d='M{x} 84L139 64Q151 115 116 130Z'/><circle cx='{x}' cy='94' r='13' fill='{skin}'/>").unwrap();
        }
    } else {
        let x = if a <= 60 { 80 + a * 2 / 5 } else { 108 };
        let ear = if a <= 60 { 24 + a / 2 } else { 65 };
        let nose = if a <= 60 {
            format!(
                "<path d='M{x} 82l5 12h-7' fill='none' stroke='#9E503F' stroke-width='2.5' opacity='.6'/>"
            )
        } else {
            String::new()
        };
        if a <= 60 {
            let dx = a / 4;
            write!(svg,"<path fill='{skin}' d='M{} 74Q45 23 82 23Q141 23 139 74L136 104Q128 143 {} 145Q48 143 {} 104Z'/>",25+dx,80+dx,28+dx).unwrap();
        } else {
            write!(svg,"<path fill='{skin}' d='M61 80Q69 25 108 33Q137 40 139 79L151 94Q152 98 139 100L133 124Q129 143 111 143Q72 139 61 106Z'/>").unwrap();
        }
        write!(svg,"{nose}<circle cx='{ear}' cy='93' r='13' fill='{skin}'/><path d='M{} 88q11 -6 9 9' fill='none' stroke='#9E503F' opacity='.5' stroke-width='3'/>",ear-6).unwrap();
        if let Some(c) = &s.earrings {
            write!(svg, "<circle cx='{ear}' cy='105' r='6' fill='{c}'/>").unwrap();
        }
        if matches!(s.age, Age::Senior) {
            write!(svg, "<path fill='#EFE7DA' d='M{} 58h16l-10 29Z'/>", ear - 7).unwrap();
        }
        if matches!(s.age, Age::Child) {
            write!(
                svg,
                "<ellipse cx='{}' cy='106' rx='10' ry='5' fill='#ED694B' opacity='.4'/>",
                x - 23
            )
            .unwrap();
        }
    }
    write!(svg, "<g fill='{hair}'>{fringe}</g></g>").unwrap();
    svg
}
pub(super) fn turned_body(s: &Style, angle: i32) -> String {
    let a = angle.abs();
    let side = angle.signum();
    let width = 1. - 0.32 * (angle as f64).to_radians().sin().abs();
    let paint = &s.shirt;
    let detail = if a >= 75 {
        let seam = if a <= 105 { 65 + side * 43 } else { 65 };
        let collar = if matches!(s.outfit, Outfit::Sweater) {
            "<path fill='none' stroke='#FFF1DC' stroke-width='8' d='M11 60L29 44L47 60L65 44L83 60L101 44L119 60'/>"
        } else if matches!(s.outfit, Outfit::Hoodie) {
            "<path fill='#142446' opacity='.3' d='M12 24Q60 0 118 24Q65 113 12 24Z'/>"
        } else {
            ""
        };
        format!(
            "<path fill='{paint}' d='M8 26Q65 -2 122 26L117 120Q65 132 13 120Z'/><path stroke='#18213B' stroke-width='3' fill='none' opacity='.22' d='M{seam} 30V115M16 111H114'/>{collar}"
        )
    } else {
        body(s)
    };
    let shade = if side < 0 {
        "M121 27Q89 73 99 123L117 120Z"
    } else {
        "M9 27Q41 73 31 123L13 120Z"
    };
    format!(
        "<g transform='translate(65 0) scale({width} 1) translate(-65 0)'>{detail}<path fill='#162539' opacity='.14' d='{shade}'/></g>"
    )
}
