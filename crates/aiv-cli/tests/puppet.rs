use aiv_compiler::{Project, story};
use serde_json::{Value, json};

fn compile(v: Value) -> anyhow::Result<Project> {
    story::compile(&v.to_string(), |_| {
        anyhow::bail!("unexpected external asset")
    })
}
fn pose(p: &Project, id: &str, t: f64) -> aiv_ir::Pose {
    let s = &p.movie.scenes[0];
    let idx = s.nodes.iter().position(|n| n.id == id).unwrap();
    s.poses(t * 48000.).unwrap()[idx]
}
fn scene(l: Value) -> Value {
    json!({"title":"Rig","scenes":[{"duration":4,"layers":[l]}]})
}

#[test]
fn wheel_contact_matches_scaled_eased_and_reversed_travel() {
    let p=compile(scene(json!({"kind":"rig","rig":"van","id":"v","scale":2,"center":[300,300],
        "keys":[{"at":1,"center":[500,300]},{"at":2,"center":[500,300]},{"at":3,"center":[300,300],"ease":"linear"}]}))).unwrap();
    for t in [0., 0.25, 1., 1.75, 2., 2.5, 3., 3.9] {
        let dx = pose(&p, "v", t).joint[0] - 300.;
        for name in ["frontWheel", "rearWheel"] {
            let angle = pose(&p, &format!("v__{name}"), t).angle;
            assert!((angle.to_radians() * 76. - dx).abs() < 0.001);
        }
    }
}
#[test]
fn gait_plants_the_paw_and_lifts_on_recovery() {
    let p=compile(scene(json!({"kind":"rig","rig":"cat","id":"kit","cycles":4,"center":[200,300],"keys":[{"at":4,"center":[680,300],"ease":"linear"}]}))).unwrap();
    let paw = |t| pose(&p, "kit__frontLeg", t).map([0., 61.]);
    let [x, y] = paw(0.);
    for t in [0.125, 0.25, 0.375, 0.5] {
        assert!((paw(t)[0] - x).abs() < 0.01);
        assert!((paw(t)[1] - y).abs() < 0.01);
    }
    assert!(paw(0.75)[1] < y - 10.);
    let idle = compile(scene(json!({"kind":"rig","rig":"dog","id":"pup"}))).unwrap();
    assert_eq!(pose(&idle, "pup__frontLeg", 0.2).angle, 0.);
    assert!(pose(&idle, "pup__tail", 0.2).angle > 10.);
}
#[test]
fn library_round_trip_and_inferred_wing() {
    let p = compile(serde_json::from_str(include_str!("../../../examples/ramble.json")).unwrap())
        .unwrap();
    assert_ne!(
        pose(&p, "bird__wing", 0.).angle,
        pose(&p, "bird__wing", 0.1).angle
    );
    assert!((pose(&p, "mill__rotor", 2.).angle - 180.).abs() < 0.001);
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("rig.aiv");
    std::fs::write(&file, p.encode().unwrap()).unwrap();
    let restored = aiv_compiler::open(&file).unwrap();
    assert_eq!(p.assets, restored.assets);
    for t in [0., 2., 4.2, 7.9] {
        let frame = |q: &Project| {
            aiv_render_cpu::render(&q.movie, &q.assets, t * 48000., [320, 180]).unwrap()
        };
        assert_eq!(frame(&p).data(), frame(&restored).data());
    }
}
#[test]
fn override_inherits_joint_and_copies_are_independent() {
    let mut v =
        scene(json!({"kind":"rig","id":"a","rig":"sandy","count":2,"step":[300,0],"delay":0.5}));
    v["rigs"] = json!([{"id":"sandy","base":"dog","parts":[{"id":"head","asset":"face"}]}]);
    v["art"] = json!([{"id":"face","svg":"<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 80 80'><circle cx='40' cy='40' r='38' fill='#FF7700'/></svg>"}]);
    let p = compile(v).unwrap();
    assert_eq!(pose(&p, "a_2__head", 0.1).opacity, 0.);
    assert_eq!(
        pose(&p, "a_2__head", 1.).joint[0] - pose(&p, "a__head", 1.).joint[0],
        300.
    );
    assert!(p.source.contains("Asset: face"));
}
#[test]
fn invalid_library_definitions_and_motion_are_rejected() {
    for layer in [
        json!({"kind":"rig","rig":"missing"}),
        json!({"kind":"rig","rig":"dog","cycles":17}),
        json!({"kind":"rig","rig":"dog","cycles":0}),
        json!({"kind":"group","rig":"dog"}),
        json!({"kind":"rig","rig":"van","keys":[{"at":1,"scale":2}]}),
        json!({"kind":"rig","rig":"cat","cycles":16,"end":0.05}),
    ] {
        assert!(compile(scene(layer)).is_err());
    }
    for parts in [
        json!([]),
        json!([{"id":"tail","asset":"a"}]),
        json!([{"id":"a","parent":"b","size":[1,2],"asset":"x"}]),
        json!([{"id":"a","parent":"b","size":[1,2],"asset":"x"},{"id":"b","parent":"a","size":[2,2],"asset":"y"}]),
        json!([{"id":"a","size":[1,1],"asset":"x"},{"id":"a","asset":"y"}]),
    ] {
        let mut v = scene(json!({"kind":"rig","rig":"dog"}));
        v["rigs"] = json!([{"id":"bad","parts":parts}]);
        assert!(compile(v).is_err());
    }
}

#[test]
fn grouped_art_keeps_joint_positions_through_a_chain() {
    let svg = "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 200 100'>\
        <g id='tip'><circle cx='10' cy='10' r='5'/></g>\
        <g id='arm'><rect x='10' y='10' width='60' height='10'/></g>\
        <g id='body'><circle cx='90' cy='40' r='25'/></g></svg>";
    let mut v = scene(
        json!({"id":"toy","kind":"rig","rig":"toyRig","cycles":1,"center":[300,200],"scale":2}),
    );
    v["motions"] = json!([{"id":"turn","angles":[0,90,0]}]);
    v["rigs"] = json!([{"id":"toyRig","svg":svg,"joints":{"arm":{"at":[70,10],"clip":"turn"},"tip":{"parent":"arm"}}}]);
    let p = compile(v).unwrap();
    for (t, expected) in [(0., [120., 120.]), (2., [240., 0.])] {
        let joint = pose(&p, "toy__tip", t).joint;
        for i in 0..2 {
            assert!((joint[i] - expected[i]).abs() < 0.001);
        }
    }
}
