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
