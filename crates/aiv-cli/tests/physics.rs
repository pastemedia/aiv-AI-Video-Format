use aiv_compiler::{Project, story};
use serde_json::{Value, json};

fn compile(mut scene: Value) -> anyhow::Result<Project> {
    if scene.get("duration").is_none() {
        scene["duration"] = json!(2);
    }
    story::compile(
        &json!({"title":"Test","scenes":[scene]}).to_string(),
        |_| panic!("unexpected asset"),
    )
}
fn node<'a>(p: &'a Project, id: &str) -> &'a aiv_ir::Node {
    p.movie.scenes[0].nodes.iter().find(|n| n.id == id).unwrap()
}
fn pos(p: &Project, id: &str, t: f64) -> [f64; 2] {
    node(p, id).position(48000. * t)
}
fn close(a: f64, b: f64, epsilon: f64) {
    assert!((a - b).abs() <= epsilon, "{a} differs from {b}")
}
#[test]
fn free_fall_then_bounce() {
    let p = compile(json!({"gravity":800,"floor":520,"layers":[
        {"kind":"circle","id":"drop","center":[500,100],"radius":20,"body":{"bounce":0.5}}
    ]}))
    .unwrap();
    close(pos(&p, "drop", 0.5)[1], 200., 1.1);
    close(pos(&p, "drop", 1.)[1], 500., 1.);
    close(pos(&p, "drop", 1.5)[1], 400., 3.);
    for i in 0..=200 {
        assert!(pos(&p, "drop", i as f64 / 100.)[1] <= 500.);
    }
}
#[test]
fn elastic_impacts_exchange_velocity() {
    for shapes in [
        ["circle", "circle"],
        ["rect", "rect"],
        ["rect", "circle"],
        ["circle", "rect"],
    ] {
        let layers = shapes
            .iter()
            .enumerate()
            .map(|(i, kind)| {
                let mut l = json!({"id":if i==0{"a"}else{"b"},"kind":kind,
                "center":[100+200*i,200],"body":{"velocity":[if i==0{200}else{0},0],"bounce":1}});
                if *kind == "circle" {
                    l["radius"] = json!(20)
                } else {
                    l["size"] = json!([40, 40])
                }
                l
            })
            .collect::<Vec<_>>();
        let p = compile(json!({"gravity":0,"layers":layers})).unwrap();
        close(pos(&p, "a", 1.5)[0], 260., 1.);
        close(pos(&p, "b", 1.5)[0], 440., 1.);
    }
}
#[test]
fn fast_small_ball_hits_static_wall() {
    let p=compile(json!({"gravity":0,"layers":[
        {"id":"ball","kind":"circle","radius":2,"center":[100,300],"body":{"velocity":[3000,0],"bounce":1}},
        {"id":"wall","kind":"rect","center":[405,300],"size":[4,180],"body":{"static":true,"bounce":1}}
    ]})).unwrap();
    assert!(pos(&p, "ball", 0.18)[0] < 190.);
    assert_eq!(pos(&p, "wall", 1.), [405., 300.]);
}
#[test]
fn unequal_mass_impulse() {
    let p=compile(json!({"gravity":0,"layers":[
        {"id":"a","kind":"circle","radius":20,"center":[100,200],"body":{"velocity":[200,0],"bounce":1}},
        {"id":"b","kind":"circle","radius":20,"center":[300,200],"body":{"mass":3,"bounce":1}}
    ]})).unwrap();
    close(pos(&p, "a", 1.5)[0], 190., 1.);
    close(pos(&p, "b", 1.5)[0], 370., 1.);
}
fn tide() -> Project {
    story::compile(include_str!("../../../examples/tide.json"), |_| panic!()).unwrap()
}
#[test]
fn tether_and_buoyancy() {
    let p = tide();
    for i in 0..=180 {
        let [x, y] = pos(&p, "bob", i as f64 / 30.);
        close((x - 990.).hypot(y - 114.), 190f64.hypot(176.), 1.2);
    }
    assert!(pos(&p, "ball", 2.)[1] > 550.);
    close(pos(&p, "ball", 6.)[1], 523., 4.);
    assert!(node(&p, "splash1_0").span.as_ref().unwrap().start > 48000);
}
#[test]
fn pinned_fabric_and_rig_motion() {
    let p = tide();
    assert!(node(&p, "flag__layer1").moves.is_empty());
    assert!(
        node(&p, "flag__layer20")
            .moves
            .iter()
            .any(|m| m.to[1].abs() > 4.)
    );
    assert!(!node(&p, "pip__torsoMotion").moves.is_empty());
    assert_eq!(
        node(&p, "pip__body").parent.as_deref(),
        Some("pip__torsoMotion")
    );
    assert_eq!(node(&p, "pip__leftLeg").parent.as_deref(), Some("pip"));
}
#[test]
fn deterministic_tracks_survive_seeks_and_reopening() {
    let p = tide();
    assert!(p.source == tide().source);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("shot.aiv");
    std::fs::write(&path, p.encode().unwrap()).unwrap();
    let restored = aiv_compiler::open(&path).unwrap();
    for t in [4., 1.95, 0.2, 1.95] {
        let frame = |p: &Project| {
            aiv_render_cpu::render(&p.movie, &p.assets, t * 48000., [320, 180]).unwrap()
        };
        assert!(frame(&p).data() == frame(&restored).data());
    }
}
#[test]
fn malformed_and_over_budget_controls() {
    for body in [
        json!({"mass":0}),
        json!({"bounce":2}),
        json!({"velocity":[4000,0]}),
        json!({"static":true,"velocity":[0,1]}),
        json!({"unknown":true}),
    ] {
        assert!(compile(json!({"layers":[{"kind":"circle","radius":10,"body":body}]})).is_err());
    }
    for scene in [
        json!({"gravity":-2,"layers":[]}),
        json!({"water":{"level":720},"layers":[]}),
        json!({"layers":[{"kind":"circle","radius":5,"cloth":true}]}),
        json!({"layers":[{"kind":"rect","size":[10,30],"rotation":30,"body":{}}]}),
        json!({"layers":[{"kind":"rect","size":[10,30],"body":{},"keys":[{"at":1,"center":[10,20]}]}]}),
        json!({"layers":[{"kind":"circle","radius":4,"natural":true}]}),
        json!({"duration":13,"layers":[{"kind":"circle","radius":5,"body":{}}]}),
        json!({"constraints":[{"from":"a","to":"a"}],"layers":[{"id":"a","kind":"circle","radius":10,"body":{}}]}),
        json!({"layers":vec![json!({"kind":"circle","radius":10,"body":{}});17]}),
    ] {
        assert!(compile(scene.clone()).is_err(), "{scene}");
    }
}
