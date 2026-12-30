use aiv_compiler::{Project, open, story};
use aiv_render_cpu::render;
use serde_json::{Value, json};

const DEMO: &str = include_str!("../../../examples/lanterns.json");
fn compile(input: &str) -> anyhow::Result<Project> {
    story::compile(input, |_| panic!("no external assets"))
}
fn scene(layers: Value) -> Value {
    json!({"title":"FX","size":[100,100],"scenes":[{"duration":2,"background":"#000000","layers":layers}]})
}
fn build(v: Value) -> Project {
    compile(&v.to_string()).unwrap()
}
fn pixel(p: &Project, t: f64, x: u32, y: u32) -> [u8; 3] {
    let img = render(&p.movie, &p.assets, t * 48000., [100, 100]).unwrap();
    let c = img.pixel(x, y).unwrap();
    [c.red(), c.green(), c.blue()]
}
#[test]
fn transitions_at_cut_middle_and_end() {
    let (old, new) = ([255, 0, 0], [0, 0, 255]);
    for kind in ["slide", "iris", "fade", "blinds", "wipe", "dissolve"] {
        let p = build(json!({"title":"Two","size":[100,100],"scenes":[
            {"duration":1,"background":"#FF0000","layers":[]},
            {"duration":1,"background":"#0000FF","transition":kind,"transitionDuration":0.8,"layers":[]}
        ]}));
        assert_eq!(pixel(&p, 1., 50, 50), old);
        assert_eq!(pixel(&p, 1.8, 50, 50), new);
        let mid = |x, y| pixel(&p, 1.4, x, y);
        match kind {
            "iris" => assert_eq!([mid(50, 50), mid(0, 0)], [new, old]),
            "slide" => assert_eq!([mid(2, 50), mid(98, 50)], [old, new]),
            "blinds" => assert_eq!([mid(2, 1), mid(2, 10)], [new, old]),
            "wipe" => assert_eq!([mid(2, 50), mid(98, 50)], [new, old]),
            "fade" => assert_eq!(mid(50, 50), [0; 3]),
            _ => assert_eq!(mid(50, 50), [188, 0, 188]),
        }
    }
}
#[test]
fn soft_alpha_shadow_and_additive_light() {
    let mut v = scene(json!([
        {"kind":"circle","center":[20,50],"radius":8,"color":"#0000FF",
        "shadow":{"offset":[26,0],"blur":5,"color":"#FF0000","opacity":1}},
        {"kind":"light","size":[38,38],"center":[46,50],"color":"#00FF00"}
    ]));
    let p = build(v.clone());
    assert_eq!(pixel(&p, 0., 20, 50), [0, 0, 255]);
    let [r, g, b] = pixel(&p, 0., 46, 50);
    assert!(r > 245 && g > 250 && b == 0);
    let [r, g, _] = pixel(&p, 0., 55, 50);
    assert!(r > 0 && r < 180 && g < 240);
    assert_eq!(pixel(&p, 0., 70, 50), [0, 0, 0]);
    v["scenes"][0]["layers"][0]["center"] = json!([-12, 50]);
    assert!(pixel(&build(v), 0., 14, 50)[0] > 240);
}
#[test]
fn depth_order_and_parallax() {
    let mut v = scene(json!([
        {"kind":"circle","id":"near","depth":3,"parallax":1.5,"radius":7,"color":"#FF0000"},
        {"kind":"circle","id":"far","depth":-3,"parallax":0.25,"radius":7,"color":"#00FF00"}
    ]));
    v["scenes"][0]["camera"] = json!({"keys":[{"at":1,"center":[70,50]}]});
    let p = build(v);
    assert_eq!(pixel(&p, 0., 50, 50), [255, 0, 0]);
    assert_eq!(pixel(&p, 1., 20, 50), [255, 0, 0]);
    assert_eq!(pixel(&p, 1., 45, 50), [0, 255, 0]);
}
#[test]
fn paths_interpolate_waypoints_and_presets_are_relative() {
    let mut v = scene(json!([
        {"kind":"circle","radius":5,"id":"a","path":[[0,40],[50,0],[100,40]],"preset":"swing","rotation":10},
        {"kind":"circle","radius":5,"id":"b","start":1,"preset":"swing","rotation":50},
        {"kind":"circle","radius":5,"id":"c","preset":"spin","path":[[0,10],[100,10]]}
    ]));
    v["presets"] = json!([{"id":"swing","keys":[{"at":0.5,"rotation":20},{"at":1,"rotation":0}]}]);
    let p = build(v);
    let s = &p.movie.scenes[0];
    let at = |t: f64| s.poses(t * 48000.).unwrap();
    assert_eq!(at(1.)[0].joint, [50., 0.]);
    assert!(at(0.5)[0].joint[1] < 20.);
    assert_eq!(at(1.)[0].angle, 30.);
    assert_eq!(at(1.5)[1].angle, 70.);
    assert_eq!(at(1.)[2].angle, 180.);
    assert_eq!(at(1.)[2].joint, [50., 10.]);
}
#[test]
fn seeded_emitters_are_reproducible_and_bounded() {
    for effect in ["snow", "rain", "sparks", "confetti", "fireflies"] {
        let mut v = scene(json!([{"kind":"particles","effect":effect,"amount":8,"seed":39}]));
        let p = build(v.clone());
        assert_eq!(p.movie.scenes[0].nodes.len(), 9);
        assert_eq!(p.source, build(v.clone()).source);
        v["scenes"][0]["layers"][0]["seed"] = json!(41);
        assert_ne!(p.source, build(v).source);
        let image = render(&p.movie, &p.assets, 48000., [100, 100]).unwrap();
        assert!(image.pixels().iter().any(|px| px.red() > 0));
    }
}
#[test]
fn reopen_and_seek_effects() {
    let p = compile(DEMO).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("lanterns.aiv");
    std::fs::write(&path, p.encode().unwrap()).unwrap();
    let q = open(&path).unwrap();
    for t in [6., 2., 4.32, 0.2] {
        let frame = |p: &Project| render(&p.movie, &p.assets, t * 48000., [320, 180]).unwrap();
        assert_eq!(frame(&p).data(), frame(&q).data());
    }
}
#[test]
fn invalid_effects_fail() {
    for l in [
        json!({"kind":"particles","effect":"rain","amount":129}),
        json!({"kind":"particles","effect":"other"}),
        json!({"kind":"light","size":[5,5],"shadow":true}),
        json!({"kind":"circle","radius":3,"shadow":{"blur":65}}),
        json!({"kind":"circle","radius":3,"path":[[1,2]]}),
        json!({"kind":"circle","radius":3,"path":[[1,2],[3,4]],"preset":"float"}),
        json!({"kind":"circle","radius":3,"parallax":0.8}),
        json!({"kind":"circle","radius":3,"preset":"lost"}),
        json!({"kind":"circle","radius":3,"preset":"spin","keys":[{"at":1,"rotation":15}]}),
    ] {
        assert!(compile(&scene(json!([l])).to_string()).is_err());
    }
    let mut v = scene(json!([]));
    v["presets"] = json!([{"id":"spin","keys":[{"at":1,"scale":1}]}]);
    assert!(compile(&v.to_string()).is_err());
    let mut v = scene(json!([]));
    v["scenes"][0]["transitionDuration"] = json!(1);
    assert!(compile(&v.to_string()).is_err());
}
