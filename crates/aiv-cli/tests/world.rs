use aiv_compiler::{Project, story};
use serde_json::{Value, json};
fn compile(v: Value) -> anyhow::Result<Project> {
    story::compile(&v.to_string(), |_| panic!("unexpected external asset"))
}
fn node<'a>(p: &'a Project, scene: usize, id: &str) -> &'a aiv_ir::Node {
    p.movie.scenes[scene]
        .nodes
        .iter()
        .find(|n| n.id == id)
        .unwrap()
}
#[test]
fn repeated_settings_and_overrides() {
    for landscape in ["mountains", "forest", "city"] {
        let make = |seed| {
            compile(json!({"title":"Visit","environments":[{"id":"park","landscape":landscape,"time":"night","crowd":3,"weather":"rain","seed":seed}],
        "scenes":[{"duration":2,"environment":"park"},{"duration":2,"environment":"park","weather":"clear","crowd":0}]})).unwrap()
        };
        let p = make(9);
        assert!(p.source == make(9).source);
        assert!(p.source != make(8).source);
        assert_eq!(
            node(&p, 0, "scenery2").center,
            node(&p, 1, "scenery2").center
        );
        assert!(
            p.movie.scenes[1]
                .nodes
                .iter()
                .all(|n| !n.id.starts_with("weather") && !n.id.starts_with("crowd"))
        );
        assert!(node(&p, 0, "weather0").moves.len() > 1);
    }
}
#[test]
fn auto_layout_respects_portrait_canvas_and_manual_placement() {
    for (size, axis) in [([360, 640], 1), ([640, 360], 0)] {
        let p = compile(
            json!({"title":"Pair","size":size,"scenes":[{"duration":1,"layout":"auto","layers":[
          {"kind":"circle","radius":400,"id":"left"},{"kind":"circle","radius":400,"id":"right"},
          {"kind":"circle","center":[25,36],"id":"manual","radius":2}]}]}),
        )
        .unwrap();
        let a = node(&p, 0, "left");
        let b = node(&p, 0, "right");
        assert!(a.center[axis] + 800. * a.tracks["scale"].initial < b.center[axis]);
        assert_eq!(node(&p, 0, "manual").center, [25., 36.]);
    }
}
#[test]
fn moving_pair_changes_center_and_zoom() {
    let p=compile(json!({"title":"Pair","scenes":[{"duration":2,"camera":{"frame":["a","b"]},"layers":[
      {"kind":"circle","radius":60,"id":"a","center":[100,320],"keys":[{"at":2,"center":[700,320]}]},
      {"kind":"circle","radius":60,"id":"b","center":[1000,320]}]}]})).unwrap();
    let pan = node(&p, 0, "cameraPan");
    assert_eq!(pan.center, [-550., -320.]);
    assert_eq!(pan.position(96000.), [-850., -320.]);
    let zoom = &node(&p, 0, "cameraView").tracks["scale"];
    assert!(zoom.at(96000.) > zoom.initial);
}
#[test]
fn carry_takes_final_transform_once() {
    let p=compile(json!({"title":"Ball","scenes":[{"duration":2,"layers":[
      {"kind":"circle","id":"ball","radius":23,"path":[[100,20],[200,250],[300,420]],"keys":[{"at":2,"opacity":0.6,"scale":1.5,"rotation":90}]}]},
      {"duration":1,"carry":["ball"]},{"duration":1,"carry":["ball"]}]})).unwrap();
    for i in [1, 2] {
        let ball = node(&p, i, "ball");
        assert_eq!(ball.center, [300., 420.]);
        assert!(ball.moves.is_empty());
        for (k, v) in [("scale", 1.5), ("rotation", 90.), ("opacity", 0.6)] {
            assert_eq!(ball.tracks[k].initial, v);
            assert!(ball.tracks[k].keys.is_empty());
        }
    }
}
#[test]
fn snowline_cut_and_portable_playback() {
    let p = story::compile(
        include_str!("../../../examples/snowline.json"),
        |_| panic!(),
    )
    .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("world.aiv");
    std::fs::write(&path, p.encode().unwrap()).unwrap();
    let restored = aiv_compiler::open(&path).unwrap();
    for id in ["pip", "stella", "crowd1", "weather0", "weather47"] {
        assert_eq!(
            node(&p, 0, id).position(168000.),
            node(&restored, 1, id).center
        );
    }
    for t in [4.2, 1.3, 3.5] {
        let frame = |p: &Project| {
            aiv_render_cpu::render(&p.movie, &p.assets, t * 48000., [320, 180]).unwrap()
        };
        assert!(frame(&p).data() == frame(&restored).data());
    }
}
#[test]
fn invalid_world_requests_are_rejected() {
    for props in [
        json!({"weather":"hail"}),
        json!({"crowd":33}),
        json!({"wind":2}),
        json!({"carry":["a"]}),
        json!({"environment":"missing"}),
        json!({"layout":"unknown"}),
        json!({"camera":{"frame":[]}}),
        json!({"camera":{"frame":["a"],"zoom":2}}),
        json!({"camera":{"frame":["a","a"]}}),
        json!({"camera":{"frame":["a"],"padding":0.5}}),
        json!({"camera":{"frame":["missing"]}}),
    ] {
        let mut s = props.clone();
        s["duration"] = json!(1);
        s["layers"] = json!([{"kind":"circle","id":"a","radius":10}]);
        assert!(
            compile(json!({"title":"Bad","scenes":[s]})).is_err(),
            "{props}"
        );
    }
}

#[test]
fn auto_layout_leaves_room_for_pinned_art() {
    let p = compile(
        json!({"title":"Avoid","scenes":[{"duration":1,"layout":"auto","layers":[
            {"id":"sign","kind":"rect","center":[640,360],"size":[320,400]},
            {"id":"star","kind":"star","size":[200,200]}
        ]}]}),
    )
    .unwrap();
    let star = node(&p, 0, "star");
    assert!((star.center[0] - 640.).abs() >= 260.);
}
