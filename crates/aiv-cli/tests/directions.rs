use aiv_compiler::story;
use serde_json::{Value, json};
use std::{fs, process::Command};

fn build(input: Value) -> anyhow::Result<(aiv_compiler::Project, story::Plan)> {
    let (p, plan) =
        story::compile_with_plan(&input.to_string(), |_| panic!("unexpected file access"))?;
    Ok((p, plan.unwrap()))
}

#[test]
fn expansion_recompiles_identically() {
    let (p, plan) =
        build(serde_json::from_str(include_str!("../../../examples/journey.json")).unwrap())
            .unwrap();
    let board: Value = serde_json::from_str(&plan.storyboard).unwrap();
    assert!(board.get("directions").is_none() && board.get("recipes").is_none());
    assert_eq!(board["characters"].as_array().unwrap().len(), 2);
    assert_eq!(board["scenes"][0]["duration"], 3.6);
    assert_eq!(board["scenes"][1]["weather"], "snow");
    assert_eq!(board["scenes"][2]["duration"], 3.);
    let (q, second) = story::compile_with_plan(&plan.storyboard, |_| panic!()).unwrap();
    assert!(second.is_none());
    assert_eq!(p.encode().unwrap(), q.encode().unwrap());
}

#[test]
fn repairs_keywords_without_changing_names_or_display_text() {
    let (p,plan)=build(json!({"title":"Test","size":[720,1280],"recipes":{"hi":"Ttile Wave at the forset!\nMria wavse"},"directions":"Scene forset at snuset\nUse hi\nWeather snwo\nShow gold star"})).unwrap();
    assert_eq!(plan.corrections.len(), 5);
    assert!(plan.corrections[2].contains("recipe hi line 1"));
    assert!(plan.storyboard.contains("Mria"));
    assert!(p.source.contains("Wave at the forset!"));
    assert_eq!(p.movie.size, [720, 1280]);
    aiv_render_cpu::render(&p.movie, &p.assets, 48000., [180, 320]).unwrap();
}

#[test]
fn defaults_and_overrides() {
    let (_,plan)=build(json!({"title":"Go","characters":[{"id":"Sky","human":{"hair":"bob"}}],"directions":"Scene city\nSky bows\nScene city for 2.25s\nSky nods\nShow red diamond\nScene city\nTitle This longer title gets extra time to read"})).unwrap();
    let v: Value = serde_json::from_str(&plan.storyboard).unwrap();
    assert_eq!(v["environments"].as_array().unwrap().len(), 1);
    assert_eq!(v["characters"][0]["human"]["hair"], "bob");
    assert_eq!(v["scenes"][1]["duration"], 2.25);
    assert!(v["scenes"][2]["duration"].as_f64().unwrap() > 3.);
}

#[test]
fn bad_directions_do_not_guess() {
    for s in [
        "",
        "Title Missing scene",
        "Scene beach",
        "Scene forest for 0s",
        "Scene city for 5sss",
        "Scene city\nMira flies",
        "Scene city\nUse other",
        "Scene city\nTitle X\nTitle Y",
        "Scene city\nA waves\nA nods",
        "Scene city\nA waves\nB nods\nC cheers\nD bows\nE waves",
    ] {
        assert!(
            build(json!({"title":"Test","directions":s})).is_err(),
            "{s}"
        );
    }
    for v in [
        json!({"directions":"Scene city","screenplay":"A: Hi"}),
        json!({"directions":"Scene city","scenes":[]}),
        json!({"directions":"Scene city","recipes":{"a":"Use a"}}),
        json!({"screenplay":"A: Go","recipes":{}}),
        json!({"directions":"Scene city\nUse a","recipes":{"a":"Scene city"}}),
    ] {
        let mut v = v;
        v["title"] = json!("No");
        assert!(build(v).is_err());
    }
}

#[test]
fn cli_validates_before_saving_expansion() {
    let d = tempfile::tempdir().unwrap();
    let file = d.path().join("input.json");
    let out = d.path().join("scenes.json");
    let run = |s: &str| {
        fs::write(&file, json!({"title":"Test","directions":s}).to_string()).unwrap();
        let r = Command::new(env!("CARGO_BIN_EXE_aiv"))
            .arg("story")
            .arg(&file)
            .arg("--out")
            .arg(&out)
            .arg("--json")
            .output()
            .unwrap();
        serde_json::from_slice::<Value>(&r.stdout).unwrap()
    };
    let error = run("Scene forest\nJump somewhere");
    assert!(error["error"].as_str().unwrap().contains("line 2"));
    assert!(!out.exists());
    let ok = run("Scene forset");
    assert_eq!(ok["corrections"].as_array().unwrap().len(), 1);
    assert!(fs::read_to_string(out).unwrap().contains("forest"));
}
