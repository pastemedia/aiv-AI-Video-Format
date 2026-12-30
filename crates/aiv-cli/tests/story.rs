use aiv_compiler::{
    compile_source, open,
    story::{PROMPT, SAMPLE, expand},
};
use aiv_render_cpu::render;
use std::{fs, process::Command};

#[test]
fn prompt_and_fenced_replies_compile() {
    let example = PROMPT.lines().find(|l| l.starts_with('{')).unwrap();
    for json in [example, SAMPLE] {
        let raw = expand(json).unwrap();
        assert_eq!(raw, expand(&format!("\n```json\n{json}\n```")).unwrap());
        let p = compile_source(raw, &Default::default()).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("story.aiv");
        fs::write(&file, p.encode().unwrap()).unwrap();
        let loaded = open(&file).unwrap();
        assert_eq!(p.source, loaded.source);
        assert_eq!(p.encode().unwrap(), loaded.encode().unwrap());
        for scene in &p.movie.scenes {
            let tick = ((scene.end + scene.start) / 2) as f64;
            assert_eq!(
                render(&p.movie, &p.assets, tick, [320, 180])
                    .unwrap()
                    .data(),
                render(&loaded.movie, &loaded.assets, tick, [320, 180])
                    .unwrap()
                    .data()
            );
        }
    }
}

#[test]
fn stagger_and_sparse_motion() {
    let src=expand(r#"{"title":"Study","scenes":[{"duration":4,"layers":[
    {"kind":"star","id":"sun","size":[60,60],"center":[100,90],"count":3,"step":[50,0],"delay":0.5,"start":0.25,"fade":[0.3,0.4],
    "keys":[{"at":1,"rotation":45},{"at":2,"center":[100,200],"rotation":90}]}]}]}"#).unwrap();
    let p = compile_source(src, &Default::default()).unwrap();
    let n = &p.movie.scenes[0].nodes[2];
    assert_eq!(n.id, "sun_3");
    assert_eq!(n.span.as_ref().unwrap().start, 60000);
    assert_eq!(n.position(108000.), [200., 145.]);
    assert_eq!(n.tracks["rotation"].at(108000.), 45.);
    assert_eq!(n.tracks["opacity"].at(60000.), 0.);
}

#[test]
fn gradient_and_form_pixels() {
    let json = r##"{"title":"Art","size":[100,100],"scenes":[{"duration":2,"background":"#000000","layers":[{"kind":"diamond","size":[100,100],"color":"#FF0000","gradient":"#0000FF"}]}]}"##;
    let p = compile_source(expand(json).unwrap(), &Default::default()).unwrap();
    let pix = render(&p.movie, &p.assets, 0., [100, 100]).unwrap();
    assert_eq!(pix.pixel(3, 3).unwrap().red(), 0);
    assert!(pix.pixel(50, 5).unwrap().red() > 230);
    assert!(pix.pixel(50, 95).unwrap().blue() > 230);
    for bad in [
        "Form: planet",
        "Gradient: red",
        "Form: ellipse\n    Form: star",
    ] {
        assert!(aiv_language::parse(&p.source.replace("Form: diamond", bad)).is_err());
    }
}

#[test]
fn bad_replies_are_rejected() {
    let prefix = r#"{"title":"Test","scenes":[{"duration":1,"layers":["#;
    for bad in [
        r#"{"kind":"pill","size":[0,20]}"#,
        r#"{"kind":"circle","radius":8,"keys":[{"at":2,"scale":3}]}"#,
        r#"{"kind":"star","size":[1,2],"count":129}"#,
        r#"{"kind":"circle","radius":2,"count":2,"delay":1}"#,
        r#"{"kind":"circle","radius":8,"id":"a\nEnd"}"#,
        r#"{"kind":"text","text":"a","color":"red"}"#,
        r#"{"kind":"text","text":"a","fade":[0,0.4],"keys":[{"at":1,"opacity":0}]}"#,
        r#"{"kind":"text","text":"a","script":"bad"}"#,
        r#"{"kind":"text","text":"a","text":"b"}"#,
    ] {
        assert!(expand(&format!("{prefix}{bad}]}}]}}")).is_err(), "{bad}");
    }
    let err = expand(&format!("{prefix}{{\"kind\":\"circle\"}}]}}]}}")).unwrap_err();
    assert!(format!("{err:#}").contains("scenes[0].layers[0]"));
}
#[test]
fn cli_checks_before_publication() {
    let d = tempfile::tempdir().unwrap();
    let input = d.path().join("model.json");
    let file = d.path().join("out.aiv");
    let run = || {
        Command::new(env!("CARGO_BIN_EXE_aiv"))
            .arg("story")
            .arg(&input)
            .arg("--json")
            .arg("--out")
            .arg(&file)
            .output()
            .unwrap()
    };
    fs::write(&input, "{}").unwrap();
    let result = run();
    assert!(!result.status.success() && !file.exists());
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&result.stdout).unwrap()["valid"],
        false
    );
    fs::write(&input, SAMPLE).unwrap();
    assert!(run().status.success());
    assert!(!run().status.success());
    assert_eq!(open(&file).unwrap().movie.frames(), 270);
}
