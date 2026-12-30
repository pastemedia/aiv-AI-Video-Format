use aiv_compiler::{Project, open, story};
use aiv_ir::{Pose, Scene};
use aiv_render_cpu::render;
use serde_json::{Value, json};

const HELLO: &str = include_str!("../../../examples/hello.json");
fn build(value: Value) -> anyhow::Result<Project> {
    story::compile(&value.to_string(), |_| anyhow::bail!("no external assets"))
}
fn scene(layers: Value) -> Value {
    json!({"title":"Studio","size":[200,200],"scenes":[{"duration":4,"layers":layers}]})
}
fn pose(s: &Scene, id: &str, seconds: f64) -> Pose {
    let index = s.nodes.iter().position(|n| n.id == id).unwrap();
    s.poses(seconds * 48000.).unwrap()[index]
}

#[test]
fn articulated_chain_independent_of_draw_order() {
    let p=build(scene(json!([
        {"kind":"circle","parent":"arm","id":"hand","center":[0,40],"radius":5},
        {"kind":"rect","id":"arm","parent":"shoulder","center":[10,0],"size":[10,40],"pivot":[0,-20],"color":"#FF0000"},
        {"kind":"group","id":"shoulder","center":[100,100],"scale":2,"opacity":0.5,"end":3,
         "keys":[{"at":2,"rotation":180,"ease":"linear"}]}
    ]))).unwrap();
    let s = &p.movie.scenes[0];
    let hand = pose(s, "hand", 1.);
    assert!((hand.joint[0] - 20.).abs() < 1e-6 && (hand.joint[1] - 120.).abs() < 1e-6);
    assert_eq!((hand.angle, hand.opacity, hand.scale), (90., 0.5, 2.));
    let pix = render(&p.movie, &p.assets, 48000., [200, 200]).unwrap();
    assert!(pix.pixel(40, 120).unwrap().red() > 170);
    assert_eq!(pix.pixel(130, 120).unwrap().red(), 16);
    assert_eq!(pose(s, "hand", 3.).opacity, 0.);
}
#[test]
fn camera_mapping_and_screen_space() {
    let mut v = scene(json!([
        {"kind":"circle","id":"world","center":[160,100],"radius":3},
        {"kind":"text","id":"title","text":"Title","center":[100,25],"fixed":true}
    ]));
    v["scenes"][0]["camera"] = json!({"keys":[{"at":2,"center":[150,100],"zoom":2,"rotation":90}]});
    let p = build(v).unwrap();
    let s = &p.movie.scenes[0];
    assert_eq!(pose(s, "world", 0.).joint, [160., 100.]);
    let world = pose(s, "world", 2.);
    assert!((world.joint[0] - 100.).abs() < 0.001 && (world.joint[1] - 80.).abs() < 0.001);
    assert_eq!(pose(s, "title", 3.).joint, [100., 25.]);
    assert_eq!(pose(s, "title", 3.).scale, 1.);
}
#[test]
fn component_scopes_and_stagger() {
    let mut v = scene(
        json!([{"kind":"component","component":"pin","id":"row","center":[20,50],"step":[80,0],"count":2,"delay":1}]),
    );
    v["components"] = json!([{"id":"pin","layers":[{"id":"axis","kind":"group","keys":[{"at":1,"rotation":90}]},{"kind":"star","id":"point","parent":"axis","center":[10,0],"size":[10,10]}]}]);
    let p = build(v).unwrap();
    let s = &p.movie.scenes[0];
    assert_eq!(pose(s, "row_2__point", 0.5).opacity, 0.);
    assert_eq!(pose(s, "row_2__point", 1.).joint, [110., 50.]);
    assert_eq!(pose(s, "row__point", 1.).joint, [20., 60.]);
    assert_eq!(pose(s, "row_2__point", 2.).joint, [100., 60.]);
}
#[test]
fn blink_boundary_character_assets_and_seek() {
    let p = story::compile(HELLO, |_| panic!("unexpected external dependency")).unwrap();
    let s = &p.movie.scenes[0];
    assert_eq!(pose(s, "pip__face__look1", 1.2).opacity, 0.);
    assert_eq!(pose(s, "pip__face__look2", 1.2).opacity, 1.);
    assert_eq!(pose(s, "pip__face__look2", 1.36).opacity, 0.);
    assert_ne!(
        pose(s, "pip__rightHand", 0.).joint,
        pose(s, "pip__rightHand", 2.).joint
    );
    assert!(p.assets.contains_key("AivBot_blink"));
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pip.aiv");
    std::fs::write(&path, p.encode().unwrap()).unwrap();
    let q = open(&path).unwrap();
    for t in [7., 1.25, 5.2, 2.] {
        let frame = |p: &Project| render(&p.movie, &p.assets, t * 48000., [320, 180]).unwrap();
        assert_eq!(frame(&p).data(), frame(&q).data());
    }
}
#[test]
fn rejects_invalid_rigs() {
    for layers in [
        json!([{"kind":"group","id":"a","parent":"b"},{"kind":"group","id":"b","parent":"a"}]),
        json!([{"kind":"group","parent":"missing"}]),
        json!([{"kind":"character","action":"fly"}]),
        json!([{"kind":"face","expression":"missing"}]),
        json!([{"kind":"character","expressions":[{"at":4,"name":"sad"}]}]),
        json!([{"kind":"group","parent":"x","fixed":true}]),
        json!([{"kind":"component","component":"lost"}]),
    ] {
        assert!(build(scene(layers)).is_err());
    }
    let mut v = scene(json!([{"kind":"component","component":"loop"}]));
    v["components"] = json!([{"id":"loop","layers":v["scenes"][0]["layers"]}]);
    assert!(build(v).is_err());
    let mut v = scene(json!([]));
    v["scenes"][0]["camera"] = json!({"zoom":0});
    assert!(build(v).is_err());
}

const STELLA: &str = include_str!("../../../examples/stella.json");
const SPEECH: &[u8] = include_bytes!("../../../examples/stella.wav");

#[test]
fn reach_and_gaze_track_moving_layer() {
    let p=build(scene(json!([
        {"kind":"character","id":"a","center":[100,150],"reach":{"right":"spark","left":[-400,124]},"lookAt":"spark"},
        {"kind":"circle","id":"spark","radius":5,"center":[220,124],"keys":[{"at":2,"center":[100,72]},{"at":4,"center":[50,124]}]}
    ]))).unwrap();
    let s = &p.movie.scenes[0];
    for t in [0., 1., 2., 3., 4.] {
        let p = pose(s, "a__rightHand", t).joint;
        let q = pose(s, "spark", t).joint;
        assert!((p[0] - q[0]).hypot(p[1] - q[1]) < 0.01);
        let left = pose(s, "a__leftHand", t).joint;
        assert!((left[0] + 98.).abs() < 0.01);
    }
    let dx = |t| pose(s, "a__face__eyes", t).joint[0] - pose(s, "a__face", t).joint[0];
    assert!(dx(0.) > 5. && dx(4.) < -5.);
}

#[test]
fn paths_use_distance_and_part_definitions_can_be_reused() {
    let mut v = scene(json!([
        {"kind":"character","id":"a","character":"nova","walkPath":[[0,100],[100,100],[100,400]]},
        {"kind":"character","id":"b","character":"nova","action":"nod"}
    ]));
    v["characters"] = json!([{"id":"nova","parts":{"body":"suit"}}]);
    v["art"] = serde_json::from_str::<Value>(STELLA).unwrap()["art"].clone();
    let p = build(v).unwrap();
    let s = &p.movie.scenes[0];
    assert_eq!(pose(s, "a", 1.).joint, [100., 100.]);
    assert_eq!(pose(s, "a", 2.).joint, [100., 200.]);
    assert_ne!(
        pose(s, "a__leftLeg", 0.).angle,
        pose(s, "a__leftLeg", 0.25).angle
    );
    assert_eq!(p.source.matches("Asset: suit").count(), 2);
}

#[test]
fn voice_tracks_silence_and_preserves_clip_offset() {
    let mut audio = SPEECH.to_vec();
    // Keep the PCM header. Replace the data with a known quiet-loud-quiet signal.
    let data = audio.windows(4).position(|w| w == b"data").unwrap() + 8;
    audio[data..].fill(0);
    audio[data + 9600..data + 28800].fill(40);
    let v = scene(json!([{"kind":"character","id":"a","voice":"line","start":1,"end":1.4}]));
    let p = story::compile(&v.to_string(), |_| Ok(audio.clone())).unwrap();
    let s = &p.movie.scenes[0];
    assert_eq!((s.audio[0].start, s.audio[0].end), (48000, 67200));
    let mouth = |t| pose(s, "a__face__mouth", t).scale;
    assert!(mouth(1.04) < 0.3 && mouth(1.2) > 1. && mouth(1.36) < 0.3);
}
#[test]
fn speaking_actor_round_trips_offline() {
    let p = story::compile(STELLA, |name| {
        assert_eq!(name, "stella");
        Ok(SPEECH.to_vec())
    })
    .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("movie.aiv");
    std::fs::write(&path, p.encode().unwrap()).unwrap();
    let q = open(&path).unwrap();
    assert_eq!(q.assets["stella"], SPEECH);
    assert_eq!(q.source, p.source);
    let s = &q.movie.scenes[0];
    let hand = pose(s, "hero__rightHand", 3.8).joint;
    let star = pose(s, "spark", 3.8).joint;
    assert!((hand[0] - star[0]).hypot(hand[1] - star[1]) < 0.01);
}
#[test]
fn rejects_bad_acting_cues() {
    for l in [
        json!({"kind":"character","voice":"../outside"}),
        json!({"kind":"character","character":"missing"}),
        json!({"kind":"character","reach":{}}),
        json!({"kind":"character","lookAt":"unknown"}),
        json!({"kind":"character","walkPath":[[1,1],[1,1]]}),
        json!({"kind":"character","walkPath":[[1,1],[2,2]],"center":[3,3]}),
        json!({"kind":"character","lookAt":[1,1],"rotation":30}),
        json!({"kind":"circle","radius":5,"voice":"line"}),
    ] {
        assert!(
            story::compile(&scene(json!([l])).to_string(), |_| panic!(
                "unexpected read"
            ))
            .is_err()
        );
    }
    assert!(story::compile(STELLA, |_| Ok(vec![0; 60])).is_err());
}
