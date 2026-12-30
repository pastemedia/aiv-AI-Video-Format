use aiv_compiler::{Project, story};
use serde_json::{Value, json};
fn compile(lines: Value) -> anyhow::Result<Project> {
    story::compile(
        &json!({"title":"Action","screenplay":{"lines":lines}}).to_string(),
        |_| panic!("unexpected file"),
    )
}
fn joint(scene: &aiv_ir::Scene, id: &str, t: f64) -> [f64; 2] {
    let n = scene.nodes.iter().position(|n| n.id == id).unwrap();
    scene.poses(t * 48000.).unwrap()[n].joint
}
#[test]
fn both_wrists_meet_and_recipients_are_inferred() {
    let p =
        compile(json!([{"pick":"A","prop":"ball"},{"give":"A","to":"B","prop":"ball"}])).unwrap();
    let s = &p.movie.scenes[1];
    let center = joint(s, "prop_ball", 1.);
    for hand in ["actor_0__rightHand", "actor_1__leftHand"] {
        let pt = joint(s, hand, 1.);
        assert!(
            (pt[0] - center[0]).hypot(pt[1] - center[1]) < 0.1,
            "{pt:?} {center:?}"
        );
    }
    assert!(joint(s, "prop_ball", 0.)[0] < center[0] && center[0] < joint(s, "prop_ball", 2.)[0]);
}
#[test]
fn carries_through_exits_and_reuses_stand() {
    let p=compile(json!([{"pick":"A","prop":"star"},"EXIT A","B: Hi","ENTER A",{"change":"A","outfit":"tee"},{"place":"A","prop":"star"},"A: Hello",{"pick":"A","prop":"star"}])).unwrap();
    let s = &p.movie.scenes;
    assert!(joint(&s[1], "prop_star", 1.6)[0] < 0.);
    assert!(!s[2].nodes.iter().any(|n| n.id == "prop_star"));
    assert!(joint(&s[3], "prop_star", 0.)[0] < 0.);
    assert!(s[6].nodes.iter().any(|n| n.id.starts_with("stand_")));
}
#[test]
fn vehicle_and_costume_replay() {
    let p = compile(
        json!([{"change":"A","outfit":"hoodie","shirt":"#CD2556"},{"drive":"A","vehicle":"car"}]),
    )
    .unwrap();
    let s = &p.movie.scenes[1];
    for t in [0., 0.5, 1.5, 3.] {
        let a = joint(s, "actor_0", t);
        let wheel = joint(s, "front", t);
        assert!((wheel[0] - a[0] - 227. * 1.125).abs() < 0.01);
    }
    assert!(p.assets.contains_key("AivWheel"));
}
#[test]
fn custom_art_in_repeated_action() {
    let doc = json!({"title":"Badge","size":[720,1280],"art":[{"id":"badge","svg":"<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 32 32'><circle cx='16' cy='16' r='15' fill='#123457'/></svg>"}],
    "screenplay":{"lines":[{"use":"swap"},{"use":"swap"}],"sequences":[{"id":"swap","lines":[
        {"pick":"A","prop":"badge"},{"give":"A","to":"B","prop":"badge"},{"give":"B","to":"A","prop":"badge"},{"place":"A","prop":"badge"}
    ]}]}});
    let p = story::compile(&doc.to_string(), |_| panic!("unexpected asset")).unwrap();
    assert!(p.assets.contains_key("badge"));
    assert_eq!(p.movie.scenes.len(), 8);
    assert!(joint(&p.movie.scenes[2], "prop_badge", 0.)[0] > 360.);
}
#[test]
fn invalid_actions_fail_locally() {
    let pick = json!({"pick":"A","prop":"parcel"});
    let give = json!({"give":"A","to":"B","prop":"parcel"});
    for lines in [
        json!([give]),
        json!([pick, give, give]),
        json!([pick, pick]),
        json!([pick,{"give":"A","to":"A","prop":"parcel"}]),
        json!([pick, "EXIT B", give]),
        json!([pick,{"pick":"B","prop":"ball"},give]),
        json!([pick,{"drive":"A","vehicle":"car"}]),
        json!([{"drive":"A","vehicle":"truck","duration":0.1}]),
        json!([{"pick":"A","prop":"../file"}]),
        json!([{"pick":"A","prop":"unknown"}]),
        json!([{"change":"A","outfit":"jacket","shirt":"red"}]),
        json!([pick,{"place":"A","prop":"parcel"},{"pick":"B","prop":"parcel"}]),
    ] {
        assert!(compile(lines.clone()).is_err(), "{lines}");
    }
}
