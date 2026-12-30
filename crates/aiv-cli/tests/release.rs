use aiv_compiler::{check, open};
use aiv_container::Document;
use std::{fs, path::Path, process::Command};
use tempfile::tempdir;
const SAMPLE: &str = "../../examples/output/focus.aiv";

#[test]
fn repair_only_derived_payloads() {
    let dir = tempdir().unwrap();
    let damaged = dir.path().join("broken.aiv");
    let dest = dir.path().join("new.aiv");
    let file = Path::new(SAMPLE);
    let original = fs::read(file).unwrap();
    let index = Document::open(file).unwrap();
    let repair = || {
        Command::new(env!("CARGO_BIN_EXE_aiv"))
            .arg("repair")
            .arg(&damaged)
            .arg("--out")
            .arg(&dest)
            .arg("--json")
            .output()
            .unwrap()
    };
    assert!(check(file, true).unwrap().rebuilt.is_empty());
    for e in index.entries() {
        let mut data = original.clone();
        data[e.offset.parse::<usize>().unwrap() + 64] ^= 1;
        fs::write(&damaged, &data).unwrap();
        assert!(open(&damaged).is_err());
        if matches!(e.kind.as_str(), "IRJS" | "TMAP") {
            let output = repair();
            assert!(output.status.success(), "{:?}", output);
            assert_eq!(open(&dest).unwrap().source, open(file).unwrap().source);
            assert!(!repair().status.success());
            fs::remove_file(&dest).unwrap();
        } else {
            assert!(!repair().status.success());
            assert!(!dest.exists());
        }
        assert_eq!(fs::read(&damaged).unwrap(), data);
    }
    fs::write(&damaged, &original[..original.len() - 1]).unwrap();
    assert!(!repair().status.success());
    assert!(!dest.exists());
}

#[test]
fn long_form_boundaries_and_gaps() {
    let mut m = open(Path::new(SAMPLE)).unwrap().movie;
    assert_eq!(m.frames(), 14400);
    for s in &m.scenes {
        assert_eq!(m.scene_at(s.start as f64).unwrap().id, s.id);
        assert_eq!(m.scene_at(s.end as f64 - 0.5).unwrap().id, s.id);
    }
    assert!(m.scene_at(m.duration as f64).is_none());
    m.scenes.remove(1);
    assert!(m.scene_at(60. * 48000.).is_none());
    assert_eq!(m.scene_at(120. * 48000.).unwrap().id, m.scenes[1].id);
}

#[test]
fn bounded_benchmark() {
    for n in ["0", "2", "241"] {
        let output = Command::new(env!("CARGO_BIN_EXE_aiv"))
            .args(["benchmark", SAMPLE, "--samples", n, "--json"])
            .output()
            .unwrap();
        assert_eq!(output.status.success(), n == "2");
        if n == "2" {
            let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
            assert_eq!(report["samples"], 2);
            assert_eq!(report["frames"], 14400);
            assert!(report["p95_ms"].as_f64().unwrap() >= report["median_ms"].as_f64().unwrap());
        }
    }
}

#[test]
fn scene_limit() {
    let scene = serde_json::json!({"duration":1,"layers":[{"kind":"circle","radius":5}]});
    let story = |n| serde_json::json!({"title":"test","scenes":vec![scene.clone();n]}).to_string();
    assert!(aiv_compiler::story::expand(&story(1000)).is_ok());
    assert!(aiv_compiler::story::expand(&story(1001)).is_err());
}
