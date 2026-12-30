use aiv_compiler::{Project, story};
use serde_json::{Value, json};

fn compile(script: Value) -> anyhow::Result<Project> {
    story::compile(
        &json!({"title":"Read through","screenplay":script}).to_string(),
        |_| anyhow::bail!("unexpected asset"),
    )
}

#[test]
fn conversational_axis_and_replay() {
    let p = compile(json!("Mira: Ready?\nRemy: Yes.\nMira: Go!")).unwrap();
    let scenes = &p.movie.scenes;
    assert_eq!(scenes[0].id, "shot1_wide");
    for (index, right) in [(1, false), (2, true)] {
        let scene = &scenes[index];
        assert!(scene.id.ends_with("_reverse"));
        let i = scene.nodes.iter().position(|n| n.id == "shoulder").unwrap();
        assert_eq!(scene.poses(0.).unwrap()[i].joint[0] > 640., right);
    }
    let frame =
        |sec: f64| aiv_render_cpu::render(&p.movie, &p.assets, 48000. * sec, [320, 180]).unwrap();
    let later = frame(3.6);
    assert_ne!(frame(0.5).data(), later.data());
    assert_eq!(frame(3.6).data(), later.data());
}

#[test]
fn groups_keep_marks_and_respect_exits() {
    let p = compile(json!({"cast":["A","B","C"],"captions":false,"lines":[
        "ENTER C",{"speaker":"A","to":"C","shot":"pair","text":"Hello."},
        "EXIT B",{"speaker":"C","shot":"wide","text":"Bye."}
    ]}))
    .unwrap();
    let s = &p.movie.scenes;
    assert_eq!(s[1].id, "shot2_pair");
    for (i, n) in [3, 2, 3, 2].into_iter().enumerate() {
        assert_eq!(
            s[i].nodes
                .iter()
                .filter(|o| o.id.ends_with("__body"))
                .count(),
            n
        );
        assert!(!s[i].nodes.iter().any(|o| o.id == "caption1"));
    }
    let x = |i: usize, t: f64| {
        let k = s[i].nodes.iter().position(|n| n.id == "actor_2").unwrap();
        s[i].poses(t * 48000.).unwrap()[k].joint[0]
    };
    assert!(x(0, 0.) > 1280.);
    assert_eq!(x(0, 1.6), x(3, 0.));
}

#[test]
fn sequence_reuses_recording_and_duration() {
    let script = json!({"title":"Echo","screenplay":{"sequences":[{"id":"echo","lines":[
        {"speaker":"Stella","voice":"gift","text":"Pip, I saved this star for you."}]}],
        "lines":[{"use":"echo"},{"use":"echo"}]}});
    let mut calls = 0;
    let p = story::compile(&script.to_string(), |id| {
        calls += 1;
        assert_eq!(id, "gift");
        Ok(include_bytes!("../../../examples/gift.wav").to_vec())
    })
    .unwrap();
    assert_eq!(calls, 1);
    assert_eq!(p.movie.scenes[1].end, 2 * 2685 * 48);
    assert_eq!(p.movie.scenes[1].id, "shot2_close");
}

#[test]
fn rejects_invalid_directions_before_asset_access() {
    for script in [
        json!(""),
        json!("Mira walks"),
        json!("Remy: "),
        json!("ENTER A\nENTER A"),
        json!("EXIT A\nA: Wait."),
        json!({"lines":[{"speaker":"A","text":"Hi","to":"A"}]}),
        json!({"lines":[{"speaker":"A","text":"Hi","shot":"reverse"}]}),
        json!({"lines":[{"speaker":"A","text":"Hi","shot":"wide","typo":0}]}),
        json!({"lines":[{"speaker":"A","text":"Hi","voice":"../bad"}]}),
        json!({"cast":["A","A"],"lines":["A: Hi"]}),
        json!({"lines":[{"use":"missing"}]}),
        json!({"lines":["A: Hi"],"sequences":[{"id":"a","lines":[{"use":"a"}]}]}),
        json!({"lines":[{"use":"a"},{"use":"a"}],"sequences":[{"id":"a","lines":vec!["A: Hello";51]}]}),
    ] {
        let doc = json!({"title":"Invalid","screenplay":script});
        assert!(
            story::compile(&doc.to_string(), |_| panic!("unexpected file access")).is_err(),
            "{doc}"
        );
    }
    assert!(
        story::compile(
            r#"{"title":"Both","screenplay":"A: Hi","scenes":[]}"#,
            |_| unreachable!()
        )
        .is_err()
    );
}

#[test]
fn six_default_actors_have_distinct_costumes() {
    let p = compile(json!({"cast":["A","B","C","D","E","F"],"lines":["A: Welcome!"]})).unwrap();
    let bodies: std::collections::BTreeSet<_> = p.movie.scenes[0]
        .nodes
        .iter()
        .filter(|n| n.id.ends_with("__body"))
        .map(|n| {
            let aiv_ir::Shape::Image { asset, .. } = &n.shape else {
                panic!("expected body artwork")
            };
            &p.assets[asset]
        })
        .collect();
    assert_eq!(bodies.len(), 6);
}

#[test]
fn style_choices_and_face_continuity() {
    for (style, expected) in [
        ("comedy", "pair"),
        ("drama", "reverse"),
        ("intimate", "close"),
    ] {
        let p = compile(json!({"style":style,"lines":["A: One.","B: Two."]})).unwrap();
        assert_eq!(p.movie.scenes[1].id, format!("shot2_{expected}"));
    }
    let p = compile(json!({"style":"drama","cast":["A","B"],"lines":[
        {"speaker":"A","text":"Really?","emotion":"fear","reaction":"surprise"},
        {"speaker":"A","text":"Yes.","shot":"pair","reaction":"joy"}
    ]}))
    .unwrap();
    let asset = |i: usize, name: &str| {
        let node = p.movie.scenes[i]
            .nodes
            .iter()
            .find(|n| n.id == name)
            .unwrap();
        let aiv_ir::Shape::Image { asset, .. } = &node.shape else {
            panic!("missing face")
        };
        asset.clone()
    };
    assert_eq!(
        asset(0, "actor_1__face__look2"),
        asset(1, "actor_1__face__look1")
    );
    assert_ne!(
        asset(1, "actor_1__face__look1"),
        asset(1, "actor_1__face__look2")
    );
}

#[test]
fn shift_follows_listener_and_preserves_recording() {
    let script = json!({"title":"Gift","screenplay":{"cast":["Stella","Pip","Jay"],"style":"intimate",
        "lines":[{"speaker":"Stella","to":"Jay","voice":"gift","text":"I saved you a star.","reaction":"joy"}]}});
    let p = story::compile(&script.to_string(), |_| {
        Ok(include_bytes!("../../../examples/gift.wav").to_vec())
    })
    .unwrap();
    let s = &p.movie.scenes[0];
    assert_eq!(s.id, "shot1_shift");
    assert_eq!(s.end, 2685 * 48);
    assert!(!s.nodes.iter().any(|n| n.id == "actor_1"));
    let pose = |id: &str, t: f64| {
        let i = s.nodes.iter().position(|n| n.id == id).unwrap();
        s.poses(t * s.end as f64).unwrap()[i]
    };
    assert!(pose("actor_2", 0.9).scale > pose("actor_2", 0.).scale);
    assert!(pose("actor_2", 0.9).joint[0] < pose("actor_2", 0.).joint[0]);
    for t in [0.1, 0.5, 0.9] {
        assert!(pose("actor_0", t).joint[0] < pose("actor_2", t).joint[0]);
        assert_eq!(pose("caption1", t).joint, pose("caption1", 0.1).joint);
    }
    assert_eq!(pose("actor_2", 0.).joint, pose("actor_2", 0.25).joint);
    assert_eq!(pose("actor_2", 0.8).joint, pose("actor_2", 0.95).joint);
}

#[test]
fn reject_conflicting_performances_and_missing_listeners() {
    for s in [
        json!({"style":"unknown","lines":["A: Hello."]}),
        json!({"lines":[{"speaker":"A","text":"Hello.","emotion":"angry"}]}),
        json!({"lines":[{"speaker":"A","text":"Hello.","shot":"shift"}]}),
        json!({"lines":[{"speaker":"A","text":"Hello.","reaction":"joy"}]}),
        json!({"lines":[{"speaker":"A","text":"Hello.","emotion":"anger","expression":"happy"}]}),
        json!({"cast":["A","B"],"lines":[{"speaker":"A","text":"Hello.","reaction":"joy","shot":"close"}]}),
        json!({"cast":["A","B"],"lines":["EXIT B",{"speaker":"A","text":"Hello.","reaction":"joy"}]}),
    ] {
        assert!(compile(s).is_err());
    }
}
