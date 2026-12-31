//! Deterministic stock illustrations. Only checked hex colors enter SVG.
use super::*;
use illustration::Palette;
#[derive(Clone, Copy, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub(super) enum Kind {
    House,
    Shop,
    Tower,
    Car,
    Bus,
    Tree,
    Pine,
    Bench,
    Table,
    Chair,
    Door,
    Lamp,
    #[serde(rename = "key")]
    DoorKey,
    Apple,
    Box,
    OpenBox,
    OpenBook,
    EmptyCup,
    LockedDoor,
    Book,
    Gift,
    Cup,
    Planter,
}
use Kind::*;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Style {
    id: String,
    ink: Option<String>,
    paper: Option<String>,
    accent: Option<String>,
    water: Option<String>,
    leaf: Option<String>,
    wood: Option<String>,
}
impl Style {
    fn paints(&self) -> [Option<&str>; 6] {
        [
            self.ink.as_deref(),
            self.paper.as_deref(),
            self.accent.as_deref(),
            self.water.as_deref(),
            self.leaf.as_deref(),
            self.wood.as_deref(),
        ]
    }
}
fn built_in(id: &str) -> Option<Palette> {
    match id {
        "coastal" => Some(Palette::Coastal),
        "storybook" => Some(Palette::Storybook),
        "noir" => Some(Palette::Noir),
        _ => None,
    }
}
pub(super) fn palette<'a>(
    styles: &'a [Style],
    base: Option<Palette>,
    id: Option<&str>,
) -> Result<[&'a str; 6]> {
    let p = id.and_then(built_in).or(base).unwrap_or(Palette::Coastal);
    let [ink, paper, accent, water] = p.colors();
    let mut paints = [ink, paper, accent, water, "#418765", "#AC6341"];
    if let Some(key) = id.filter(|s| built_in(s).is_none()) {
        let style = styles
            .iter()
            .find(|s| s.id == key)
            .with_context(|| format!("unknown prop style {key}"))?;
        for (dest, src) in paints.iter_mut().zip(style.paints()) {
            if let Some(c) = src {
                *dest = c;
            }
        }
    }
    Ok(paints)
}
pub(super) fn prepare(story: &mut Story) -> Result<()> {
    ensure!(story.styles.len() <= 64, "maximum 64 styles");
    let mut names = BTreeSet::new();
    for s in &story.styles {
        ensure!(
            built_in(&s.id).is_none() && names.insert(name(Some(&s.id), "", 0)?),
            "reserved or duplicate style {}",
            s.id
        );
        for c in s.paints().into_iter().flatten() {
            color(c)?;
        }
    }
    let mut artwork = std::collections::BTreeMap::new();
    for l in story
        .scenes
        .iter_mut()
        .flat_map(|s| &mut s.layers)
        .chain(story.components.iter_mut().flat_map(|c| &mut c.layers))
    {
        if l.kind != "prop" {
            ensure!(l.change_from.is_none(), "changeFrom requires a prop");
            ensure!(
                l.prop.is_none() && l.style.is_none() && l.floors.is_none() && l.lit.is_none(),
                "prop, style, floors and lit require kind prop"
            );
            continue;
        }
        let k = l.prop.take().context("prop layer requires prop")?;
        ensure!(l.asset.is_none(), "prop generates its own asset");
        let floors = l.floors.take();
        let building = matches!(k, House | Shop | Tower);
        ensure!(
            floors.is_none_or(|n| building && (1..=6).contains(&n)),
            "floors requires a building and 1..6"
        );
        ensure!(
            l.lit.is_none() || building || k == Lamp,
            "lit requires a building or lamp"
        );
        let paints = palette(&story.styles, story.illustration, l.style.take().as_deref())?;
        let size = k.size(floors);
        if let Some(old) = l.change_from.take() {
            ensure!(
                matches!(
                    (old, k),
                    (Book, OpenBook)
                        | (OpenBook, Book)
                        | (Box, OpenBox)
                        | (OpenBox, Box)
                        | (LockedDoor, Door)
                ),
                "unsupported prop state change"
            );
            let svg = old.draw(
                size,
                paints,
                l.color.as_deref().map(color).transpose()?,
                0,
                false,
            );
            let id = format!("Prop_{}", &aiv_container::hash(svg.as_bytes())[..32]);
            artwork.entry(id.clone()).or_insert(svg);
            l.previous_art = Some(id);
        }
        let svg = k.draw(
            size,
            paints,
            l.color.as_deref().map(color).transpose()?,
            l.door_phase,
            l.lit.take().unwrap_or(k == Lamp),
        );
        let id = format!("Prop_{}", &aiv_container::hash(svg.as_bytes())[..32]);
        artwork.entry(id.clone()).or_insert(svg);
        ensure!(artwork.len() <= 256, "maximum 256 distinct props");
        l.color = None;
        l.kind = "image".into();
        l.asset = Some(id);
        l.size.get_or_insert(size);
    }
    // Unplaced components need no assets in the final movie.
    story.processed.extend(artwork.keys().cloned());
    story
        .art
        .extend(artwork.into_iter().map(|(id, svg)| Artwork {
            id,
            svg: Some(svg),
            png: None,
        }));
    Ok(())
}
// Split only after the stationary carrier has supplied its local grip.
pub(super) fn apply_changes(story: &mut Story) -> Result<()> {
    for scene in &mut story.scenes {
        let mut before = Vec::new();
        for layer in &mut scene.layers {
            ensure!(
                layer.crossfade_at.is_none() || layer.crossfade_from.is_some(),
                "crossfadeAt requires crossfadeFrom"
            );
            if let Some(asset) = layer.crossfade_from.take() {
                ensure!(
                    layer.kind == "image"
                        && layer.previous_art.is_none()
                        && layer.keys.is_empty()
                        && layer.start.is_none()
                        && layer.end.is_none()
                        && layer.fade.is_none()
                        && layer.opacity.is_none(),
                    "crossfadeFrom needs one stationary full-shot image"
                );
                ensure!(
                    story.art.iter().any(|a| a.id == asset),
                    "unknown crossfade artwork {asset}"
                );
                let mut old = layer.clone();
                old.id = Some(format!("prior{}", before.len()));
                old.asset = Some(asset);
                let start = ms(layer.crossfade_at.unwrap_or_default())?;
                let end = ms(scene.duration)?.min(start + 480);
                ensure!(end >= start + 120, "allow 0.12s for a device change");
                let end = end as f64 / 1000.;
                let fade = |at, alpha| Key {
                    at,
                    opacity: Some(alpha),
                    ease: Some("linear".into()),
                    ..Default::default()
                };
                if start > 0 {
                    let at = start as f64 / 1000.;
                    old.keys.push(fade(at, 1.));
                    layer.keys.push(fade(at, 0.));
                }
                old.keys.push(fade(end, 0.));
                layer.opacity = Some(0.);
                layer.keys.push(fade(end, 1.));
                before.push(old);
                continue;
            }
            let Some(asset) = layer.previous_art.take() else {
                continue;
            };
            ensure!(
                layer.keys.is_empty() && layer.start.is_none() && layer.end.is_none(),
                "changeFrom needs a stationary full-shot prop"
            );
            let id = layer.id.as_deref().context("state change requires an id")?;
            let mut old = layer.clone();
            old.id = Some(format!("prior{}", before.len()));
            ensure!(old.id.as_deref() != Some(id), "reserved state id");
            old.asset = Some(asset);
            let at = (ms(scene.duration)? / 2) as f64 / 1000.;
            old.end = Some(at);
            layer.start = Some(at);
            before.push(old);
        }
        scene.layers.extend(before);
    }
    Ok(())
}
impl Kind {
    pub(super) fn size(self, floors: Option<u8>) -> [f64; 2] {
        match self {
            House | Shop | Tower => [
                180.,
                80. + 60.
                    * f64::from(floors.unwrap_or(match self {
                        House => 2,
                        Shop => 1,
                        _ => 5,
                    })),
            ],
            Car => [240., 110.],
            Bus => [320., 140.],
            Tree | Pine => [160., 260.],
            Lamp => [64., 240.],
            DoorKey | Apple | Box | OpenBox | OpenBook | EmptyCup | Book | Gift | Cup => [80., 64.],
            Planter => [96., 90.],
            Bench | Table => [180., 100.],
            Door | LockedDoor => [200., 400.],
            Chair => [80., 110.],
        }
    }
    fn draw(
        self,
        [w, h]: [f64; 2],
        [ink, paper, accent, water, leaf, wood]: [&str; 6],
        paint: Option<&str>,
        phase: u8,
        lit: bool,
    ) -> String {
        let mut s = format!("<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 {w} {h}'>");
        let glass = if lit { "#FFDA79" } else { ink };
        let body = paint.unwrap_or(match self {
            Tree | Pine => leaf,
            Bench | Table | Chair => wood,
            Lamp => ink,
            Shop => paper,
            Tower => water,
            _ => accent,
        });
        match self{
 House|Shop|Tower=>{
 let base=h as i32-80;
 write!(s,"<rect y='49' width='180' height='{}' fill='{body}'/><path fill='{ink}' opacity='.16' d='M0 49H180V{}H157V58H0Z'/>",base+31,base+80).unwrap();
 match self{
 House=>write!(s,"<path fill='{ink}' d='M124 32V9H144V39L180 52H0L90 0Z'/><circle cx='90' cy='31' r='11' fill='{paper}'/>"),
 Shop=>write!(s,"<path fill='{body}' d='M6 50V20H57Q90 -18 123 20H174V50Z'/><path fill='{accent}' d='M0 39H180V50H0Z'/><circle cx='90' cy='22' r='12' fill='{accent}'/>"),
 _=>write!(s,"<path fill='{ink}' d='M0 50V34H32V18H62V0H118V18H148V34H180V50Z'/>")
 }.unwrap();
 for y in (63..base+10).step_by(60){
 for x in [15,68,121]{
 write!(s,"<g transform='translate({x} {y})'><rect width='42' height='41' rx='4' fill='{glass}'/><path fill='{paper}' d='M-3 40H45V45H-3ZM0 10H42V13H0ZM20 0H23V41H20Z'/><path fill='{paper}' opacity='.28' d='M0 0H19L0 27Z'/></g>").unwrap();
 }}
 write!(s,"<g transform='translate(0 {base})'><path fill='{ink}' d='M0 73H180V80H0ZM16 18H108V63H16ZM118 16H163V74H118Z'/><path fill='{glass}' d='M20 23H104V59H20ZM124 22H157V55H124Z'/><path fill='{paper}' opacity='.48' d='M41 22H60L35 59H20ZM66 22H73L48 59H41ZM83 22H87V59H83Z'/><circle fill='{paper}' cx='153' cy='62' r='3'/>").unwrap();
 if self==Shop{
 for i in 0..10{
 let c=if i%2==0{accent}else{paper};
 write!(s,"<path transform='translate({} 0)' fill='{c}' d='M0 0H18V19Q9 32 0 19Z'/>",i*18).unwrap();
 }
 }else{write!(s,"<path fill='{ink}' d='M0 2H180V10H0Z'/>").unwrap();}
 s.push_str("</g>");
 }
 Car|Bus=>{
 let bus=self==Bus;
 let (y,x2)=if bus{(114,267)}else{(86,192)};
 if bus{
 write!(s,"<rect x='4' y='3' width='310' height='115' rx='18' fill='{body}'/><path fill='{paper}' d='M4 70H314V84H4ZM14 8Q14 0 32 0H288L302 8Z'/><rect x='204' y='16' width='40' height='95' fill='{ink}'/><path fill='{water}' d='M208 21H221V77H208ZM227 21H240V77H227Z'/>").unwrap();
 for x in [14,61,108,155,254]{write!(s,"<g transform='translate({x} 16)'><rect width='42' height='46' rx='6' fill='{ink}'/><path fill='{water}' d='M3 14H39V42H3Z'/><path fill='{paper}' opacity='.4' d='M15 14H25L9 42H3Z'/></g>").unwrap();}
 }else{
 write!(s,"<path fill='{body}' d='M4 86V52Q4 42 28 40L55 8Q62 2 84 2H128Q142 2 151 12L181 42Q229 43 236 63V86Z'/><path fill='{ink}' d='M45 41L68 11H97V41ZM105 11H135L165 41H105Z'/><path fill='{water}' d='M105 15H132L155 37H105ZM53 37L71 15H94V37Z'/><path fill='{paper}' d='M116 15H126L111 37H105ZM4 46H181V50H4Z'/><path fill='{ink}' d='M106 54H121V58H106Z'/>").unwrap();
 }
 write!(s,"<g transform='translate(0 {y})'><rect y='-9' width='{w}' height='12' rx='5' fill='{ink}'/><circle fill='#FFEBAD' cx='{}' cy='-18' r='7'/><rect x='4' y='-29' width='10' height='17' fill='#D03938'/>",w-14.).unwrap();
 for x in [48,x2]{for (r,c) in [(23,ink),(13,paper),(7,water)]{write!(s,"<circle cx='{x}' r='{r}' fill='{c}'/>").unwrap();}}
 s.push_str("</g>");
 }
 Tree|Pine=>{
 write!(s,"<path fill='{wood}' d='M67 260L76 163L33 113L80 150L135 94L88 166L94 260Z'/>").unwrap();
 if self==Tree{
 for (x,y,r) in [(49,109,48),(110,109,49),(78,58,57)]{write!(s,"<circle cx='{x}' cy='{y}' r='{r}' fill='{body}'/>").unwrap();}
 write!(s,"<path fill='{paper}' opacity='.32' d='M27 56Q39 0 88 7Q55 15 27 56Z'/><path fill='{ink}' opacity='.23' d='M7 129Q65 156 131 37Q135 55 133 67C196 119 124 186 75 146Q37 174 7 129Z'/>").unwrap();
 }else{write!(s,"<path fill='{body}' d='M80 0L133 94L112 91L151 151L127 147L160 205H0L33 147L9 151L48 91L27 94Z'/><path fill='{ink}' opacity='.3' d='M80 0L108 105L80 90L115 161L80 146V205H160L127 147L151 151L112 91L133 94Z'/>").unwrap();}
 }
 Lamp=>write!(s,"<path fill='{body}' d='M16 240V226H23V214H28V73H16L7 26H0L28 8V0H36V8L64 26H57L48 73H36V214H41V226H48V240Z'/><path fill='{glass}' d='M14 30H50L44 64H20Z'/><path fill='{paper}' d='M25 34H29V59H25Z'/>").unwrap(),
 Planter=>write!(s,"<path fill='{leaf}' d='M48 57Q5 49 0 16Q27 18 40 38Q30 17 48 0Q66 17 56 38Q69 18 96 16Q91 49 48 57Z'/><path fill='{body}' d='M11 47H85L75 90H21Z'/><path fill='{ink}' opacity='.3' d='M11 56H84L75 90H58L66 62H13Z'/>").unwrap(),
 DoorKey=>write!(s,"<path d='M22 29L62 6L76 27L67 34L60 24L55 28L59 35L50 40L46 33L29 43Z' fill='#FFCB45' stroke='#6D4023' stroke-width='3'/><circle cx='21' cy='42' r='18' fill='#FFCB45' stroke='#6D4023' stroke-width='3'/><circle cx='21' cy='42' r='9' fill='#167E89' stroke='#FFF4AC' stroke-width='3'/>").unwrap(),
 Apple=>write!(s,"<path d='M40 17Q35 7 42 1' fill='none' stroke='{ink}' stroke-width='5'/><path d='M40 14Q44 -2 62 3Q57 15 40 14Z' fill='#6ABC55'/><path d='M40 17C-3 -3 16 72 37 62Q40 60 44 62C64 70 82 0 40 17Z' fill='#ED3646' stroke='#952142' stroke-width='2'/><ellipse cx='28' cy='28' rx='5' ry='8' fill='#FFB889'/>").unwrap(),
 Box|OpenBox=>{if self==OpenBox {write!(s,"<rect x='6' y='2' width='68' height='28' rx='4' fill='#A44530'/><rect x='12' y='7' width='56' height='17' rx='2' fill='#733437'/><path d='M9 28H71L65 40H15Z' fill='#452733'/>").unwrap();}
 write!(s,"<rect x='7' y='36' width='66' height='28' rx='3' fill='#BD5A32'/><path d='M10 40H70M10 59H70' stroke='#FCA85D' stroke-width='3'/>").unwrap();
 if self==Box{write!(s,"<rect x='4' y='22' width='72' height='16' rx='3' fill='#E88341'/>").unwrap();}
 write!(s,"<rect x='34' y='36' width='12' height='12' rx='2' fill='#FFDA59'/>").unwrap();},
 OpenBook=>write!(s,"<path d='M1 11L40 15L79 11V59L40 64L1 59Z' fill='#167E89'/><path d='M4 5Q25 2 40 12Q55 2 76 5V55Q55 52 40 60Q25 52 4 55Z' fill='#FFF2C9'/><path d='M40 12V60M10 17L33 20M10 25L33 28M10 33L33 36M10 41L28 44M47 20L70 17M47 28L70 25M47 36L70 33M47 44L62 42' stroke='#936449' stroke-width='2'/>").unwrap(),
 Book=>write!(s,"<rect x='4' y='1' width='72' height='62' rx='6' fill='{ink}'/><rect x='5' y='1' width='70' height='50' rx='5' fill='#167E89'/><path d='M14 2H20V51H14Z' fill='#095362'/><path d='M27 12H65V16H27ZM34 21H58V24H34Z' fill='#FFDA77'/><path d='M13 52H73V60H13Q6 56 13 52Z' fill='{paper}'/><path d='M52 53H60V64L56 61L52 64Z' fill='#F45D4D'/>").unwrap(),
 Gift=>write!(s,"<rect x='7' y='20' width='66' height='44' rx='3' fill='#C72D50'/><rect x='3' y='14' width='74' height='15' rx='3' fill='#F65761'/><path fill='#FFD561' d='M34 14H46V64H34Z'/><path d='M40 15Q15 16 22 5Q30 -2 40 15Q51 -2 58 5Q65 16 40 15Z' fill='none' stroke='#FFD561' stroke-width='5'/>").unwrap(),
 Cup|EmptyCup=>write!(s,"<path d='M55 16Q86 12 68 37L54 42' fill='none' stroke='#F5A426' stroke-width='8'/><path d='M6 9H61L57 52Q56 64 42 64H23Q11 64 10 52Z' fill='#FFBE43'/><ellipse cx='33.5' cy='9' rx='27.5' ry='7' fill='#FFF0CF'/><ellipse cx='34' cy='10' rx='23' ry='4' fill='{}'/><path d='M9 34H59' stroke='{paper}' stroke-width='7'/>",if self==Cup{"#643528"}else{"#FFDB8D"}).unwrap(),
 Door|LockedDoor=>{
 let inset = phase as i32 * 5;
 let x = 186 - phase as i32 * 23;
 write!(s,"<rect width='200' height='400' rx='6' fill='{paper}'/><rect x='10' y='10' width='180' height='390' fill='{ink}'/><path fill='{water}' d='M14 14H186V396H14Z'/><path fill='{ink}' opacity='.35' d='M14 14H186V90L14 260Z'/><path fill='{body}' d='M14 14L{x} {}V{}L14 396Z'/><path fill='{paper}' opacity='.28' d='M22 27L{} {}V160L22 178Z'/><circle cx='{}' cy='215' r='8' fill='#FFDA79'/>",14+inset,396-inset,x-8,27+inset,x-12).unwrap();
 if self==LockedDoor {write!(s,"<path d='M78 191V172A22 22 0 0 1 122 172V191' fill='none' stroke='{ink}' stroke-width='10'/><rect x='63' y='184' width='74' height='62' rx='8' fill='#FFD154' stroke='{ink}' stroke-width='5'/><circle cx='100' cy='208' r='9' fill='{ink}'/><rect x='96' y='210' width='8' height='19' fill='{ink}'/>").unwrap();}
 }
 Bench|Chair|Table=>{
 let (a,b)=(w as i32-24,h as i32);
 for x in [12,a]{write!(s,"<rect x='{x}' y='{}' width='12' height='{}' fill='{ink}'/>",if self==Table{22}else{6},if self==Table{78}else{b-6}).unwrap();}
 let rows:&[i32]=if self==Table{&[10]}else{&[0,22,53]};
 for y in rows{write!(s,"<rect y='{y}' width='{w}' height='18' rx='4' fill='{body}'/><rect y='{}' width='{w}' height='4' fill='{ink}' opacity='.28'/>",y+14).unwrap();}
 }
 }
        s.push_str("</svg>");
        s
    }
}
