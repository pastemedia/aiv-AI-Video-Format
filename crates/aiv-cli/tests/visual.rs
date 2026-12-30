use aiv_compiler::{Project, open, story};
use aiv_render_cpu::render;
use serde_json::{Value, json};

fn compile(v: Value) -> anyhow::Result<Project> {
    story::compile(&v.to_string(), |_| panic!("external file"))
}
fn scene(layers: Value) -> Value {
    json!({"title":"Study","size":[100,100],"fps":10,"scenes":[{"duration":1,"background":"#000000","layers":layers}]})
}
fn red(p: &Project, t: f64, x: u32, y: u32) -> u8 {
    render(&p.movie, &p.assets, 48000. * t, [100, 100])
        .unwrap()
        .pixel(x, y)
        .unwrap()
        .red()
}
#[test]
fn reflected_morph_has_no_frame_gaps() {
    let p = compile(scene(
        json!([{"kind":"vector","center":[50,25],"size":[100,50],
    "d":"M0 0H30V60H0Z","morph":"M70 0H100V60H70Z","reflection":0.5}]),
    ))
    .unwrap();
    assert_eq!(p.assets.len(), 10);
    assert_eq!(red(&p, 0., 15, 10), 255);
    assert_eq!(red(&p, 0.95, 15, 10), 0);
    assert_eq!(red(&p, 0.95, 85, 10), 255);
    assert!((120..=195).contains(&red(&p, 0.95, 85, 90)));
    for i in 0..10 {
        assert_eq!(red(&p, i as f64 / 10., 15 + i * 70 / 9, 15), 255);
    }
}
#[test]
fn curved_draw_starts_blank_and_obeys_mask_and_clip() {
    let p=compile(scene(json!([
        {"kind":"vector","id":"window","size":[100,100],"d":"M10 0H90V100H10Z"},
        {"kind":"vector","size":[100,100],"mask":"window","clip":[0,0,70,100],"draw":8,"d":"M0 50 C30 50 70 50 100 50"}
    ]))).unwrap();
    assert_eq!(red(&p, 0., 20, 50), 0);
    assert_eq!(red(&p, 0.4, 20, 50), 255);
    assert_eq!(red(&p, 0.4, 58, 50), 0);
    assert_eq!(red(&p, 0.95, 58, 50), 255);
    for x in [5, 80] {
        assert_eq!(red(&p, 0.95, x, 50), 0);
    }
}
#[test]
fn material_dedup_and_look_overrides() {
    let layers: Vec<_> = ["wood", "water", "linen", "metal"]
        .iter()
        .map(|m| json!({"kind":"texture","size":[40,40],"material":m,"color":"#FF6644"}))
        .collect();
    let p=compile(json!({"title":"Swatches","looks":[{"id":"warm","background":"#102030","atmosphere":"dust","grade":{"filter":"sunset"}}],
        "scenes":[{"duration":1,"look":"warm","layers":layers},{"duration":1,"look":"warm","layers":layers,"atmosphere":"clear","grade":{"filter":"noir"}}]})).unwrap();
    assert_eq!(p.assets.len(), 4);
    let scenes = &p.movie.scenes;
    assert_eq!(scenes[0].nodes.len(), 7);
    assert_eq!(scenes[1].nodes.len(), 4);
    assert_eq!(
        scenes[1].grade.as_ref().unwrap().filter.as_deref(),
        Some("noir")
    );
    assert_eq!(scenes[0].background, scenes[1].background);
}
#[test]
fn stillwater_seeks_after_reopen() {
    let p = story::compile(include_str!("../../../examples/tarn.json"), |_| panic!()).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.aiv");
    std::fs::write(&path, p.encode().unwrap()).unwrap();
    let q = open(&path).unwrap();
    for t in [3.98, 0., 1.21, 3.98] {
        let frame = |p: &Project| render(&p.movie, &p.assets, t * 48000., [240, 135]).unwrap();
        assert_eq!(frame(&p).data(), frame(&q).data());
    }
}
#[test]
fn invalid_visuals_rejected() {
    for patch in [
        json!({"d":"M0 0 L10"}),
        json!({"d":"M0 0L5 5' onclick='bad"}),
        json!({"d":"M0 0L1001 10"}),
        json!({"reflection":1.5}),
        json!({"morph":"M0 0L1 1"}),
        json!({"draw":2,"stroke":3}),
        json!({"kind":"rect"}),
        json!({"kind":"texture","material":"wood"}),
    ] {
        let mut layer = json!({"kind":"vector","size":[50,50],"d":"M10 10H90V90Z"});
        layer
            .as_object_mut()
            .unwrap()
            .extend(patch.as_object().unwrap().clone());
        assert!(compile(scene(json!([layer]))).is_err(), "{patch}");
    }
    assert!(
        compile(json!({"title":"Missing","screenplay":{"look":"missing","lines":["A: Hi"]}}))
            .is_err()
    );
}

#[test]
fn tweens_align_reversed_outlines_and_repeat_without_gaps() {
    let mut v = scene(json!([{"kind":"vector","size":[100,100],"tween":"flip"}]));
    v["tweens"] = json!([{"id":"flip","shapes":["square","M92 92V8H8V92Z","square"],"repeat":2}]);
    let p = compile(v.clone()).unwrap();
    assert_eq!(p.assets.len(), 1);
    for i in 0..10 {
        assert_eq!(red(&p, i as f64 / 10., 10, 10), 255);
    }
    v["tweens"][0]["shapes"] = json!(["square", "circle", "square"]);
    let p = compile(v).unwrap();
    for (t, expected) in [(0., 255), (0.25, 0), (0.5, 255), (0.75, 0), (0.99, 255)] {
        assert_eq!(red(&p, t, 12, 12), expected);
        assert_eq!(red(&p, t, 50, 50), 255);
    }
}

#[test]
fn tween_validation_and_wind_limits() {
    let mut v = scene(json!([{"kind":"vector","size":[100,100],"tween":"a"}]));
    assert!(compile(v.clone()).is_err());
    for shapes in [
        json!(["star"]),
        json!(["heart", "M0 0L30 50"]),
        json!(["circle", "M0 0L1 1Z"]),
        json!(["square", "M0 0H4V6ZM2 2L4 4Z"]),
    ] {
        v["tweens"] = json!([{"id":"a","shapes":shapes}]);
        assert!(compile(v.clone()).is_err());
    }
    v["tweens"] = json!([{"id":"a","shapes":["diamond","triangle"],"repeat":2}]);
    assert!(compile(v.clone()).is_err());
    v["tweens"][0]["repeat"] = json!(1);
    assert!(compile(v.clone()).is_ok());
    v["scenes"][0]["layers"][0]["draw"] = json!(1);
    assert!(compile(v).is_err());
    let mut actor =
        scene(json!([{"kind":"character","id":"hero","character":"Aya","expression":"curious"}]));
    actor["characters"] =
        json!([{"id":"Aya","human":{"hair":"ponytail","cape":"#AA0011","wind":0}}]);
    let p = compile(actor.clone()).unwrap();
    assert!(
        p.source.contains("Object hero__tuft image") && !p.source.contains("Rotate hero__tuft")
    );
    actor["characters"][0]["human"]["wind"] = json!(1.1);
    assert!(compile(actor).is_err());
}
