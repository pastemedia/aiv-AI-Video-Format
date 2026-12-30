use aiv_compiler::{Project, open, story};
use aiv_render_cpu::render;
use serde_json::{Value, json};
fn compile(v: Value) -> anyhow::Result<Project> {
    story::compile(&v.to_string(), |_| panic!("unexpected asset"))
}
fn scene(layers: Value) -> Value {
    json!({"title":"Study","size":[160,100],"scenes":[{"duration":2,"background":"#000000","layers":layers}]})
}
fn pixel(p: &Project, t: f64, x: u32, y: u32) -> [u8; 3] {
    let img = render(&p.movie, &p.assets, t * 48000., [160, 100]).unwrap();
    let c = img.pixel(x, y).unwrap();
    [c.red(), c.green(), c.blue()]
}

#[test]
fn shared_animated_mask_intersects_canvas_clip() {
    let p=compile(scene(json!([
        {"kind":"rect","size":[160,100],"mask":"iris","clip":[0,0,160,50],"color":"#FF0000"},
        {"kind":"rect","size":[160,100],"mask":"iris","clip":[0,50,160,50],"color":"#00FF00"},
        {"kind":"circle","id":"iris","radius":22,"opacity":0.5,"center":[30,50],"end":1.5,"keys":[{"at":1,"center":[130,50]}]}
    ]))).unwrap();
    assert_eq!(pixel(&p, 0., 30, 45), [188, 0, 0]);
    assert_eq!(pixel(&p, 0., 30, 55), [0, 188, 0]);
    assert_eq!(pixel(&p, 1., 30, 45), [0; 3]);
    assert_eq!(pixel(&p, 1., 130, 45), [188, 0, 0]);
    assert_eq!(pixel(&p, 1.6, 130, 45), [0; 3]);
}
#[test]
fn blend_modes_in_linear_light() {
    for (mode, expected) in [
        ("normal", [0, 255, 0]),
        ("add", [255, 255, 0]),
        ("multiply", [0; 3]),
        ("screen", [255, 255, 0]),
        ("overlay", [255, 0, 0]),
        ("difference", [255, 255, 0]),
    ] {
        let p = compile(scene(json!([
            {"kind":"circle","radius":20,"color":"#FF0000"},
            {"kind":"circle","radius":18,"color":"#00FF00","blend":mode}
        ])))
        .unwrap();
        assert_eq!(pixel(&p, 0., 80, 50), expected, "{mode}");
    }
}
#[test]
fn grade_respects_letterbox_and_seek() {
    let mut v = scene(json!([]));
    v["scenes"][0]["background"] = json!("#D89655");
    v["scenes"][0]["grade"] = json!({"filter":"noir","grain":0.6,"vignette":0.9});
    let p = compile(v).unwrap();
    let a = pixel(&p, 0., 80, 50);
    assert_eq!(a[0], a[2]);
    assert!(a[0] > pixel(&p, 0., 2, 2)[0]);
    let frame = |t| render(&p.movie, &p.assets, t, [200, 200]).unwrap();
    assert_eq!(frame(100.).pixel(80, 10).unwrap().red(), 0);
    assert_ne!(frame(0.).data(), frame(48000.).data());
    assert_eq!(frame(0.).data(), frame(0.).data());
}
#[test]
fn reveal_uses_final_anchor_and_layer_time() {
    let p = compile(scene(
        json!([{"kind":"text","text":"ABCD","font":32,"start":0.4,
        "typography":{"reveal":"typewriter","seconds":1,"tracking":3,"bold":true}}]),
    ))
    .unwrap();
    let ink = |t: f64| {
        let img = render(&p.movie, &p.assets, t * 48000., [160, 100]).unwrap();
        let mut cols = (0..160)
            .filter(|&x| (0..100).any(|y| img.pixel(x, y).unwrap().red() > 0))
            .collect::<Vec<_>>();
        (cols.first().copied(), cols.pop())
    };
    assert_eq!(ink(0.4), (None, None));
    assert_eq!(ink(0.55).0, ink(1.6).0);
    assert!(ink(0.55).1 < ink(1.6).1);
}
#[test]
fn template_values_stay_literal_and_local() {
    let mut v = json!({"title":"Cards","templates":[{"id":"card","background":"#123456","grade":{"filter":"teal"},"layers":[
        {"id":"title","kind":"text","text":"{{name}}","typography":{"italic":true}}
    ]}],"scenes":[
        {"duration":2,"template":"card","values":{"name":"{{other}}\nEnd"}},
        {"duration":2,"template":"card","values":{"name":"Second"},"background":"#FEFEFE","layers":[{"kind":"circle","radius":3}]}
    ]});
    let p = compile(v.clone()).unwrap();
    assert_eq!(p.movie.scenes[0].background, 0x123456);
    assert_eq!(p.movie.scenes[1].background, 0xfefefe);
    assert_eq!(p.movie.scenes[1].nodes.len(), 2);
    assert!(p.source.contains(r#"Text: "{{other}}\nEnd""#));
    v["scenes"][1]["values"] = json!({});
    assert!(compile(v).is_err());
}
#[test]
fn atlas_round_trip() {
    let p = story::compile(include_str!("../../../examples/atlas.json"), |_| panic!()).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("atlas.aiv");
    std::fs::write(&path, p.encode().unwrap()).unwrap();
    let q = open(&path).unwrap();
    for t in [5.2, 1.1, 4.1, 2.6] {
        let frame = |p: &Project| render(&p.movie, &p.assets, t * 48000., [320, 180]).unwrap();
        assert_eq!(frame(&p).data(), frame(&q).data());
    }
}
#[test]
fn invalid_compositions_rejected() {
    let mut missing = scene(json!([]));
    missing["scenes"][0]
        .as_object_mut()
        .unwrap()
        .remove("layers");
    assert!(
        format!("{:#}", compile(missing).err().unwrap()).contains("requires layers or template")
    );
    for l in [
        json!({"kind":"circle","radius":5,"mask":"missing"}),
        json!({"kind":"rect","size":[10,20],"id":"self","mask":"self"}),
        json!({"kind":"group","clip":[0,0,10,10]}),
        json!({"kind":"circle","radius":5,"clip":[5,5,-10,5]}),
        json!({"kind":"circle","radius":5,"blend":"foo"}),
        json!({"kind":"text","text":"test","typography":{"reveal":"wave","seconds":3}}),
        json!({"kind":"text","text":"test","typography":{"leading":-2}}),
        json!({"kind":"text","text":"test","typography":{"unknown":5}}),
    ] {
        assert!(compile(scene(json!([l]))).is_err());
    }
    let mut v = scene(json!([]));
    v["scenes"][0]["grade"] = json!({"grain":4});
    assert!(compile(v).is_err());
}
