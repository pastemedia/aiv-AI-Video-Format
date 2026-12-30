use aiv_compiler::{Project, story};
use aiv_ir::{Pose, Scene};
use serde_json::{Value, json};

fn build(story: Value) -> anyhow::Result<Project> {
    story::compile(&story.to_string(), |_| {
        anyhow::bail!("unexpected external file")
    })
}
fn example() -> Value {
    serde_json::from_str(include_str!("../../../examples/quick-human.json")).unwrap()
}
fn pose(s: &Scene, id: &str, sec: f64) -> Pose {
    let i = s.nodes.iter().position(|n| n.id == id).unwrap();
    s.poses(sec * 48000.).unwrap()[i]
}
#[test]
fn every_look_and_gesture_is_self_contained() {
    for (i, g) in ["open", "fist", "thumbs", "point", "peace", "relaxed"]
        .into_iter()
        .enumerate()
    {
        let mut v = example();
        v["characters"][0]["human"] = json!({"hair":(["crop","bun","curls","bob"][i%4]),"outfit":(["hoodie","tee","jacket"][i%3])});
        v["scenes"][0]["layers"][0]["gesture"] = json!(g);
        let p = build(v).unwrap();
        assert!(p.assets.keys().all(|a| a.starts_with("Cast_")));
        assert!(p.assets.len() >= 8);
        aiv_render_cpu::render(&p.movie, &p.assets, 48000., [320, 180]).unwrap();
    }
}
#[test]
fn routine_scales_to_the_actor_span() {
    let mut v = example();
    v["routines"] = json!([{"id":"hi","steps":[{"at":0,"pose":"bow","gesture":"open"},{"at":0.5,"expression":"wink","pose":"cheer","gesture":"peace"}]}]);
    v["scenes"] = json!([{"duration":5,"layers":[
        {"kind":"character","id":"one","character":"Mira","start":1,"end":3,"routine":"hi"},
        {"kind":"character","id":"two","character":"Mira","start":1,"routine":"hi"}
    ]}]);
    let p = build(v).unwrap();
    let s = &p.movie.scenes[0];
    for (id, sec) in [("one", 2.), ("two", 3.)] {
        let a = format!("{id}__rightHand");
        let b = format!("{a}2");
        assert_eq!(pose(s, &a, sec - 0.01).opacity, 1.);
        assert_eq!(pose(s, &a, sec).opacity, 0.);
        assert_eq!(pose(s, &b, sec).opacity, 1.);
        assert_eq!(pose(s, &format!("{id}__face__look2"), sec).opacity, 1.);
    }
}
#[test]
fn walking_bends_knees_and_keeps_soles_level() {
    let p = story::compile(include_str!("../../../examples/encore.json"), |_| panic!()).unwrap();
    let s = &p.movie.scenes[0];
    for i in 0..60 {
        let t = i as f64 / 24.;
        for side in ["left", "right"] {
            assert!(pose(s, &format!("mira__{side}Foot"), t).angle.abs() < 1e-6);
        }
    }
    assert!(
        pose(s, "mira__leftFoot", 0.325).joint[1] + 10.
            < pose(s, "mira__rightFoot", 0.325).joint[1]
    );
    assert!(
        pose(s, "mira__rightFoot", 0.975).joint[1] + 10.
            < pose(s, "mira__leftFoot", 0.975).joint[1]
    );
}
#[test]
fn acting_and_carry_preserve_wardrobe() {
    for id in ["shy", "proud", "worried", "excited"] {
        let mut v = example();
        v["scenes"] = json!([{"duration":3,"layers":[{"kind":"character","character":"Mira","id":"lead","routine":id}]},{"duration":1,"carry":["lead"]}]);
        let p = build(v).unwrap();
        let outfit = |s: &Scene| {
            serde_json::to_value(&s.nodes.iter().find(|n| n.id == "lead__body").unwrap().shape)
                .unwrap()
        };
        assert_eq!(outfit(&p.movie.scenes[0]), outfit(&p.movie.scenes[1]));
        assert!(p.movie.scenes[0].nodes.len() > p.movie.scenes[1].nodes.len());
    }
}
#[test]
fn dialogue_gaze_and_reach_work_together() {
    let mut v = example();
    v["scenes"] = json!([{"duration":2,"dialogue":[{"speaker":"lead","text":"Hello","duration":1}],"layers":[
        {"id":"lead","kind":"character","character":"Mira","natural":true,"lookAt":[770,340],"reach":{"right":[770,340]},"gesture":"point"}]}]);
    let p = build(v).unwrap();
    let s = &p.movie.scenes[0];
    assert!(
        s.nodes
            .iter()
            .any(|n| n.id.starts_with("lead__face__sound"))
    );
    for t in [0., 0.5, 1.5] {
        let [x, y] = pose(s, "lead__rightHand", t).joint;
        assert!((x - 770.).hypot(y - 340.) < 0.1);
    }
}
#[test]
fn cast_round_trip_and_seek() {
    let p = story::compile(include_str!("../../../examples/encore.json"), |_| panic!()).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("cast.aiv");
    std::fs::write(&path, p.encode().unwrap()).unwrap();
    let q = aiv_compiler::open(&path).unwrap();
    for t in [4.8, 0.4, 2.6, 5.9] {
        let frame = |p: &Project| {
            aiv_render_cpu::render(&p.movie, &p.assets, t * 48000., [320, 180]).unwrap()
        };
        assert!(frame(&p).data() == frame(&q).data());
    }
}
#[test]
fn rejects_bad_styles_and_cues() {
    for style in [
        json!({"hair":"invalid"}),
        json!({"skin":"red'/>"}),
        json!({"outfit":"coat"}),
        json!({"shirt":"#INVALID"}),
    ] {
        let mut v = example();
        v["characters"][0]["human"] = style;
        assert!(build(v).is_err());
    }
    for steps in [
        json!([]),
        json!([{"at":1,"pose":"stand"}]),
        json!([{"at":0}]),
        json!([{"at":0.6,"head":"right"},{"at":0.1,"head":"left"}]),
    ] {
        let mut v = example();
        v["routines"] = json!([{"id":"test","steps":steps}]);
        assert!(build(v).is_err());
    }
    let mut v = example();
    v["characters"][0]["parts"] = json!({"head":"actor"});
    assert!(build(v).is_err());
}
