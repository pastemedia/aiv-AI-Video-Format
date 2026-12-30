use super::*;

pub(super) fn head(s: &Style) -> String {
    let skin = &s.skin;
    let hair = &s.hair_color;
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
        Hair::Crop | Hair::Ponytail | Hair::Quiff => "",
    };
    let fringe = match s.hair {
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
    format!("<g fill='{hair}'>{back}<ellipse cx='80' cy='72' rx='63' ry='60'/></g>
    <g fill='{skin}'><circle cx='24' cy='93' r='13'/><circle cx='136' cy='93' r='13'/>
    <path d='M25 74Q25 23 80 23Q135 23 135 74L132 104Q126 143 80 145Q34 143 28 104Z'/></g>
    <path d='M79 82L75 92Q75 95 82 94' fill='none' stroke='#9E503F' stroke-width='2.5' opacity='.55' stroke-linecap='round'/>
    <g fill='{hair}'>{fringe}</g>")
}
pub(super) fn body(s: &Style) -> String {
    let (skin, shirt) = (&s.skin, &s.shirt);
    let detail = match s.outfit {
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
