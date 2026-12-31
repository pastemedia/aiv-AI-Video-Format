use aiv_compiler::story;
use aiv_language::parse;
use aiv_render_cpu::render;
use serde_json::json;
use std::{
    fs,
    io::Write,
    process::{Command, Stdio},
};
use tempfile::tempdir;

#[test]
fn svg_isolated_group_depth_is_bounded() {
    let ok = br#"<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 10 10'>
        <g opacity='0.5'><g opacity='0.5'><rect width='10' height='10' opacity='0.5'/></g></g></svg>"#;
    assert!(aiv_assets::svg(ok).is_ok());

    let mut deep = String::from("<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 10 10'>");
    for _ in 0..3 {
        deep.push_str("<g opacity='0.5'>");
    }
    deep.push_str("<rect width='10' height='10'/>");
    for _ in 0..3 {
        deep.push_str("</g>");
    }
    deep.push_str("</svg>");
    let err = aiv_assets::svg(deep.as_bytes()).err().unwrap();
    assert!(format!("{err:#}").contains("budget exceeded"), "{err:#}");
}

#[test]
fn slide_transition_handles_odd_narrow_aspect_ratios() {
    let src = "\
AIV 1.0
Title: \"Narrow\"
Size: 1x8192
FPS: 30
Duration: 2s
Scene a from 0s to 1s
  Background: #112233
End
Scene b from 1s to 2s
  Background: #445566
  Transition: slide 500ms
End
";
    let movie = parse(src).unwrap();
    let img = render(&movie, &Default::default(), 48000. + 12000., [8191, 1]).unwrap();
    assert_eq!([img.width(), img.height()], [8191, 1]);
}

#[test]
fn degenerate_light_does_not_propagate_nan() {
    let src = "\
AIV 1.0
Title: \"Light\"
Size: 100x100
FPS: 30
Duration: 1s
Scene s from 0s to 1s
  Background: #000000
  Object g group
    Center: 50, 50
    Scale: 0.001
  End
  Object g2 group
    Parent: g
    Center: 0, 0
    Scale: 0.001
  End
  Object lamp rect
    Parent: g2
    Form: light
    Center: 0, 0
    Size: 0.0001, 0.0001
    Color: #FFFFFF
  End
End
";
    let movie = parse(src).unwrap();
    let img = render(&movie, &Default::default(), 0., [100, 100]).unwrap();
    assert!(
        img.pixels()
            .iter()
            .all(|p| p.red() == 0 && p.green() == 0 && p.blue() == 0)
    );
}

#[test]
fn movie_tick_stays_below_duration_for_last_frame() {
    let m = aiv_ir::Movie {
        title: "Long".into(),
        size: [16, 16],
        fps: [23_999_999, 100_000],
        duration: 48000 * 86400,
        scenes: vec![],
        audio: vec![],
    };
    let last = m.frames() - 1;
    let t = m.tick(last);
    assert!(
        t < m.duration as f64,
        "tick {t} reached duration {}",
        m.duration
    );
}

#[test]
fn language_whitespace_and_title_bounds() {
    let src = "\
AIV\t  1.0
Title: \"Spaced\"
Size: 160x90
FPS: 30
Duration: 2s
Scene s from 0s to 2s
  Background: #000000
  Object dot circle
    Center: 10, 10
    Radius: 5px
    Color: #FFFFFF
    Shadow: 4,\t 6 4 #000000 0.5
  End
  Move dot from 10,  10 to 80,\t40 from 0s to 1s ease linear
End
";
    assert!(parse(src).is_ok());

    let huge_title = "A".repeat(4097);
    let bad = src.replace("\"Spaced\"", &format!("\"{huge_title}\""));
    let err = parse(&bad).err().unwrap();
    assert!(
        format!("{err:#}").contains("title budget exceeded"),
        "{err:#}"
    );
}

#[test]
fn blocking_crosses_validates_partner_spacing_and_order() {
    let bad_partner_gap = json!({
        "title": "TightSwap",
        "characters": [
            {"id": "A", "human": {"shirt": "#336699"}},
            {"id": "B", "human": {"shirt": "#993366"}},
            {"id": "C", "human": {"shirt": "#339966"}}
        ],
        "scenes": [{
            "duration": 6,
            "actingGroup": ["A", "B", "C"],
            "performances": [
                {"actor": "A", "partner": "B", "action": "asks", "at": 0}
            ],
            "blocking": [
                {"kind": "crosses", "actor": "B", "value": "C", "at": 1.5, "duration": 2.0}
            ],
            "layers": [
                {"id": "a", "kind": "character", "character": "A", "center": [300, 440], "scale": 0.5},
                {"id": "b", "kind": "character", "character": "B", "center": [420, 440], "scale": 0.5},
                {"id": "c", "kind": "character", "character": "C", "center": [680, 440], "scale": 1.5}
            ]
        }]
    });
    assert!(story::compile(&bad_partner_gap.to_string(), |_| panic!()).is_err());

    // Right-hand performer speaks first in a 2-person blocking scene.
    let right_first = json!({
        "title": "RightFirst",
        "characters": [
            {"id": "A", "human": {"shirt": "#336699"}},
            {"id": "B", "human": {"shirt": "#993366"}}
        ],
        "scenes": [{
            "duration": 6,
            "performances": [
                {"actor": "B", "partner": "A", "action": "asks", "at": 0}
            ],
            "blocking": [
                {"kind": "crosses", "actor": "B", "value": "A", "at": 1.5, "duration": 2.5}
            ],
            "layers": [
                {"id": "a", "kind": "character", "character": "A", "center": [420, 440], "scale": 0.8},
                {"id": "b", "kind": "character", "character": "B", "center": [860, 440], "scale": 0.8}
            ]
        }]
    });
    assert!(story::compile(&right_first.to_string(), |_| panic!()).is_ok());

    // 16 cues + crossing in a 2-person scene must stay within compiled beat limits.
    let cues: Vec<_> = (0..16)
        .map(|i| {
            let (actor, partner) = if i % 2 == 0 { ("A", "B") } else { ("B", "A") };
            json!({"actor": actor, "partner": partner, "action": "asks", "at": i as f64 * 1.6})
        })
        .collect();
    let busy_crossing = json!({
        "title": "SixteenCues",
        "characters": [
            {"id": "A", "human": {"shirt": "#336699"}},
            {"id": "B", "human": {"shirt": "#993366"}}
        ],
        "scenes": [{
            "duration": 30,
            "performances": cues,
            "blocking": [
                {"kind": "crosses", "actor": "A", "value": "B", "at": 4.0, "duration": 2.5}
            ],
            "layers": [
                {"id": "a", "kind": "character", "character": "A", "center": [420, 440], "scale": 0.8},
                {"id": "b", "kind": "character", "character": "B", "center": [860, 440], "scale": 0.8}
            ]
        }]
    });
    assert!(story::compile(&busy_crossing.to_string(), |_| panic!()).is_ok());
}

#[test]
fn devices_without_directions_and_prop_with_furniture_are_rejected() {
    let stray_devices = json!({
        "title": "StrayDevices",
        "art": [
            {"id": "off", "svg": "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 10 10'><circle cx='5' cy='5' r='4'/></svg>"},
            {"id": "on", "svg": "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 10 10'><rect width='10' height='10'/></svg>"}
        ],
        "devices": {
            "lamp": {
                "initial": "off",
                "states": {"off": {"art": "off"}, "on": {"art": "on"}}
            }
        },
        "screenplay": "Mira: Hello."
    });
    assert!(story::compile(&stray_devices.to_string(), |_| panic!()).is_err());

    let prop_with_furniture = json!({
        "title": "Conflict",
        "directions": "Scene library at night\nPlace table desk at 50%\nProp gift at 80%\nMira walks to desk"
    });
    assert!(story::compile(&prop_with_furniture.to_string(), |_| panic!()).is_err());

    let case_ok = json!({
        "title": "CaseOk",
        "directions": "Scene harbor at sunset for 5S\nProp Gift at 85%\nMira asks Kai\nAt 1.5S Kai approaches gift for 2S"
    });
    story::compile(&case_ok.to_string(), |_| panic!()).unwrap();
}

#[test]
fn cli_exit_codes_stdin_limit_and_import_validation() {
    let bin = env!("CARGO_BIN_EXE_aiv");
    let tmp = tempdir().unwrap();

    // Missing file with "unsupported" in its name must exit 5 (I/O), not 4.
    let missing = tmp.path().join("unsupported_name.aiv");
    let out = Command::new(bin)
        .args(["validate"])
        .arg(&missing)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(5), "{out:?}");

    // Oversized stdin storyboard (> 1 MiB) must exit 7 (budget exceeded).
    let mut child = Command::new(bin)
        .args(["story", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let big = vec![b' '; 1024 * 1024 + 16];
    let _ = child.stdin.take().unwrap().write_all(&big);
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(7), "{out:?}");

    // Corrupt PNG (valid 24-byte IHDR header, truncated body) must be rejected on import.
    let proj = tmp.path().join("proj");
    fs::create_dir(&proj).unwrap();
    let bad_png = tmp.path().join("bad.png");
    fs::write(
        &bad_png,
        b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR\x00\x00\x00\x01\x00\x00\x00\x01",
    )
    .unwrap();
    let out = Command::new(bin)
        .args(["import"])
        .arg(&bad_png)
        .args(["--as", "bad", "--project"])
        .arg(&proj)
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(!proj.join("assets/bad.png").exists());
}
