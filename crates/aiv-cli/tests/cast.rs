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

fn dance() -> Value {
    serde_json::from_str(include_str!("../../../examples/quick-dance.json")).unwrap()
}
#[test]
fn canon_staggers_the_same_pose_and_resolves_camera() {
    let mut v = dance();
    v["scenes"][0]["duration"] = json!(2.5);
    v["scenes"][0]["choreography"] =
        json!({"cast":["Mira","Jay"],"moves":["sway"],"stagger":0.5,"camera":"sweep"});
    let p = build(v).unwrap();
    let s = &p.movie.scenes[0];
    let arm = |who: &str, t: f64| {
        pose(s, &format!("{who}__leftArm"), t).angle - pose(s, &format!("{who}__rightArm"), t).angle
    };
    assert!((arm("Mira", 0.5) - arm("Jay", 0.5)).abs() > 40.);
    assert!((arm("Mira", 0.5) - arm("Jay", 1.)).abs() < 0.01);
    assert!(pose(s, "Mira", 0.).joint[0] > pose(s, "Mira", 2.4).joint[0]);
    assert_eq!(
        s.nodes
            .iter()
            .filter(|n| n.id.ends_with("__leftShin"))
            .count(),
        2
    );
}
#[test]
fn dance_accessories_survive_offline_round_trip() {
    let v = serde_json::from_str(include_str!("../../../examples/ripple.json")).unwrap();
    let p = build(v).unwrap();
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("test.aiv");
    std::fs::write(&file, p.encode().unwrap()).unwrap();
    let copy = aiv_compiler::open(&file).unwrap();
    assert_eq!(copy.source, p.source);
    assert_eq!(copy.assets, p.assets);
    for s in &copy.movie.scenes {
        let node = |id: &str| s.nodes.iter().find(|n| n.id == id).unwrap();
        assert_eq!(node("Jay__glasses").parent.as_deref(), Some("Jay__face"));
        assert_eq!(node("Jay__fringe").parent.as_deref(), Some("Jay__scarf"));
        assert!(!node("Jay__fringe").tracks.is_empty());
        assert_eq!(node("Mira__badge").parent.as_deref(), Some("Mira__body"));
    }
    for t in [0., 3.7, 7.99] {
        let draw = |p: &Project| {
            aiv_render_cpu::render(&p.movie, &p.assets, t * 48000., [320, 180]).unwrap()
        };
        assert_eq!(draw(&p).data(), draw(&copy).data());
    }
}
#[test]
fn rejects_invalid_choreography_and_accessories() {
    for (field, bad) in [
        ("cast", json!([])),
        ("cast", json!(["A", "A"])),
        ("cast", json!(["A", "B", "C", "D", "E", "F", "G"])),
        ("moves", json!([])),
        ("moves", json!(["fly"])),
        ("moves", json!(vec!["bow"; 17])),
        ("stagger", json!(3.5)),
        ("stagger", json!(-1)),
        ("camera", json!("spin")),
    ] {
        let mut v = dance();
        v["scenes"][0]["choreography"][field] = bad;
        assert!(build(v).is_err(), "{field}");
    }
    let mut v = dance();
    v["scenes"][0]["camera"] = json!({"zoom":1.2});
    assert!(build(v).is_err());
    for field in ["badge", "glasses", "scarf"] {
        let mut v = dance();
        v["characters"] = json!([{"id":"Mira","human":{(field):"missing"}}]);
        assert!(build(v).is_err());
    }
}
#[test]
fn new_poses_also_work_on_explicit_character_layers() {
    for pose in ["leanLeft", "leanRight", "stretch", "shrug"] {
        let mut v = example();
        let actor = &mut v["scenes"][0]["layers"][0];
        actor.as_object_mut().unwrap().remove("action");
        actor["pose"] = json!(pose);
        build(v).unwrap();
    }
}

fn beacon() -> Value {
    serde_json::from_str(include_str!("../../../examples/beacon.json")).unwrap()
}
#[test]
fn illustration_palettes_share_art_without_alias_conflicts() {
    let mut ids = std::collections::BTreeSet::new();
    for (palette, accent) in [
        ("storybook", "#F48564"),
        ("coastal", "#FC6948"),
        ("noir", "#DA424B"),
    ] {
        let mut v = beacon();
        v["illustration"] = json!(palette);
        let (p, plan) = story::compile_with_plan(&v.to_string(), |_| panic!()).unwrap();
        let q = build(serde_json::from_str(&plan.unwrap().storyboard).unwrap()).unwrap();
        assert_eq!(p.encode().unwrap(), q.encode().unwrap());
        let mut painted = p.assets.iter().filter(|(id, _)| id.starts_with("Paint_"));
        let (id, data) = painted.next().unwrap();
        assert!(ids.insert(id.clone()));
        assert!(painted.next().is_none());
        let svg = std::str::from_utf8(data).unwrap();
        assert!(svg.contains(accent) && !svg.contains("{{"));
        assert_eq!(
            p.assets
                .keys()
                .filter(|id| id.starts_with("Harbor_"))
                .count(),
            5
        );
        for s in &p.movie.scenes {
            let hat = s
                .nodes
                .iter()
                .find(|n| n.id.ends_with("__headwear"))
                .unwrap();
            assert_eq!(hat.parent.as_deref(), Some("subject1__head"));
            assert!(matches!(&hat.shape,aiv_ir::Shape::Image{asset,..} if asset==id));
        }
        let s = &p.movie.scenes[0];
        let head = pose(s, "subject0__head", 1.);
        let body = pose(s, "subject0__body", 1.);
        assert!((head.scale / body.scale - 1.1).abs() < 0.001);
        assert!(p.source.contains("Size: 148.2,126"));
        aiv_render_cpu::render(
            &p.movie,
            &p.assets,
            p.movie.duration as f64 - 1.,
            [320, 180],
        )
        .unwrap();
    }
}
#[test]
fn illustration_rejects_unresolved_colors_and_invalid_proportions() {
    for (field, bad) in [
        ("headScale", json!(0.79)),
        ("headScale", json!(1.26)),
        ("torsoWidth", json!(0.84)),
        ("torsoWidth", json!(1.21)),
        ("headwear", json!("invalid name")),
        ("shirt", json!("{{sky}}")),
        ("hair", json!("custom")),
    ] {
        let mut v = beacon();
        v["characters"][0]["human"][field] = bad;
        assert!(build(v).is_err(), "{field}");
    }
    let mut v = beacon();
    v["illustration"] = json!("unknown");
    assert!(build(v).is_err());
    let mut v = beacon();
    v["art"][0]["svg"] =
        json!("<svg xmlns='http://www.w3.org/2000/svg'><circle fill='{{missing}}' r='1'/></svg>");
    assert!(build(v).is_err());
    let mut v = beacon();
    v.as_object_mut().unwrap().remove("illustration");
    assert!(build(v).is_err());
}
