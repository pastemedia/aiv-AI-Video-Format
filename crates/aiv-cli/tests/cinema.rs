use aiv_compiler::{check, open, story};
use aiv_language::parse;
use aiv_render_cpu::render;
use serde_json::{Value, json};
use std::process::Command;
use tempfile::tempdir;

fn compile_story(v: Value) -> anyhow::Result<aiv_compiler::Project> {
    story::compile(&v.to_string(), |_| panic!("unexpected external asset"))
}

fn rgb_at(p: &aiv_compiler::Project, sec: f64, size: [u32; 2], x: u32, y: u32) -> [u8; 3] {
    let img = render(&p.movie, &p.assets, sec * 48000., size).unwrap();
    let c = img.pixel(x, y).unwrap();
    [c.red(), c.green(), c.blue()]
}

#[test]
fn motion2d_affine_squash_stretch_bezier_and_on_twos() {
    let v = json!({
        "title": "Motion2D",
        "size": [200, 200],
        "fps": 24,
        "scenes": [{
            "duration": 2,
            "background": "#000000",
            "layers": [
                {
                    "id": "squashed",
                    "kind": "rect",
                    "center": [100, 100],
                    "size": [40, 40],
                    "scaleX": 2.0,
                    "scaleY": 0.5,
                    "color": "#FFFFFF"
                },
                {
                    "id": "stepped",
                    "kind": "circle",
                    "center": [20, 30],
                    "radius": 6,
                    "stepFrames": 2,
                    "color": "#FF4444",
                    "keys": [
                        {"at": 1.0, "center": [180, 30], "ease": "bezier(0.2, 1.3, 0.4, 1.0)"},
                        {"at": 1.5, "center": [180, 60], "ease": "hold"}
                    ]
                }
            ]
        }]
    });
    let p = compile_story(v).unwrap();
    // Squashed 40x40 with scaleX=2, scaleY=0.5 -> 80x20 centered at (100,100)
    assert_eq!(rgb_at(&p, 0., [200, 200], 135, 100), [255, 255, 255]);
    assert_eq!(rgb_at(&p, 0., [200, 200], 100, 115), [0, 0, 0]);
    assert_eq!(rgb_at(&p, 0., [200, 200], 100, 107), [255, 255, 255]);

    // Stepped on 2s at 24fps: frame 0 and frame 1 share exact quantized pose, frame 2 moves
    let f0 = render(&p.movie, &p.assets, p.movie.tick(0), [200, 200]).unwrap();
    let f1 = render(&p.movie, &p.assets, p.movie.tick(1), [200, 200]).unwrap();
    let f2 = render(&p.movie, &p.assets, p.movie.tick(2), [200, 200]).unwrap();
    assert_eq!(f0.data(), f1.data());
    assert_ne!(f1.data(), f2.data());

    // Hold ease keeps y=30 until t=1.5s, then snaps to y=60
    let poses_mid = p.movie.scenes[0]
        .poses_with_fps(1.25 * 48000., p.movie.fps)
        .unwrap();
    let poses_end = p.movie.scenes[0]
        .poses_with_fps(1.55 * 48000., p.movie.fps)
        .unwrap();
    let idx = p.movie.scenes[0]
        .nodes
        .iter()
        .position(|n| n.id == "stepped")
        .unwrap();
    assert!((poses_mid[idx].joint[1] - 30.0).abs() < 1e-6);
    assert!((poses_end[idx].joint[1] - 60.0).abs() < 1e-6);

    // Round-trip container validation checks motion2d feature flag
    let dir = tempdir().unwrap();
    let path = dir.path().join("motion2d.aiv");
    std::fs::write(&path, p.encode().unwrap()).unwrap();
    let checked = check(&path, false).unwrap();
    let feats = checked.features.as_array().unwrap();
    assert!(feats.iter().any(|f| f == "motion2d"));
}

#[test]
fn precomp_unified_opacity_rim_shade_blur_and_group_mask() {
    // 1. Unified group opacity prevents overlapping children from bleeding seams
    let seam_test = json!({
        "title": "UnifiedOpacity",
        "size": [160, 100],
        "scenes": [{
            "duration": 2,
            "background": "#000000",
            "layers": [
                {"id": "hero", "kind": "group", "composite": true, "center": [0, 0], "opacity": 0.5},
                {"id": "a", "kind": "rect", "parent": "hero", "center": [60, 50], "size": [60, 40], "color": "#FFFFFF"},
                {"id": "b", "kind": "rect", "parent": "hero", "center": [90, 50], "size": [60, 40], "color": "#FFFFFF"}
            ]
        }]
    });
    let p = compile_story(seam_test).unwrap();
    let left_only = rgb_at(&p, 0., [160, 100], 45, 50);
    let overlap = rgb_at(&p, 0., [160, 100], 75, 50);
    assert_eq!(left_only, overlap);
    assert_eq!(left_only, [188, 188, 188]);

    // 2. Alpha-locked directional rim light & cel shading on a composite group
    let lit = json!({
        "title": "KlausLighting",
        "size": [160, 160],
        "scenes": [{
            "duration": 2,
            "background": "#000000",
            "grade": {"filter": "golden", "bloom": 0.25, "temperature": 0.2},
            "layers": [
                {
                    "id": "char",
                    "kind": "group",
                    "composite": true,
                    "center": [0, 0],
                    "fx": {
                        "rim": {"angle": 180.0, "width": 8.0, "softness": 2.0, "color": "#FFE088", "intensity": 1.4},
                        "shade": {"angle": 180.0, "width": 12.0, "softness": 2.0, "color": "#182444", "opacity": 0.75},
                        "outline": {"width": 2.0, "color": "#101018", "opacity": 1.0}
                    }
                },
                {"id": "body", "kind": "circle", "parent": "char", "center": [80, 80], "radius": 40, "color": "#886655"}
            ]
        }]
    });
    let lp = compile_story(lit).unwrap();
    let left_rim = rgb_at(&lp, 0., [160, 160], 44, 80);
    let center_mid = rgb_at(&lp, 0., [160, 160], 80, 80);
    let right_shade = rgb_at(&lp, 0., [160, 160], 114, 80);
    // Left edge (facing light at 180 deg) must be much brighter than center; right edge darker
    assert!(
        left_rim[0] > center_mid[0] + 20,
        "expected bright rim on left: {left_rim:?} vs {center_mid:?}"
    );
    assert!(
        right_shade[0] + 10 < center_mid[0],
        "expected cel shadow on right: {right_shade:?} vs {center_mid:?}"
    );

    // 3. Animated rack-focus blur track + composite group mask source + extended blend modes
    let focus = json!({
        "title": "RackFocus",
        "size": [160, 100],
        "scenes": [{
            "duration": 2,
            "background": "#101020",
            "layers": [
                {"id": "mgrp", "kind": "group", "composite": true, "center": [0, 0]},
                {"id": "mc1", "kind": "circle", "parent": "mgrp", "center": [60, 50], "radius": 24, "color": "#FFFFFF"},
                {"id": "mc2", "kind": "circle", "parent": "mgrp", "center": [95, 50], "radius": 24, "color": "#FFFFFF"},
                {
                    "id": "card",
                    "kind": "rect",
                    "center": [80, 50],
                    "size": [160, 100],
                    "color": "#FF6622",
                    "mask": "mgrp",
                    "blend": "soft-light",
                    "blur": 0.0,
                    "keys": [{"at": 1.0, "blur": 12.0, "ease": "ease-out"}]
                }
            ]
        }]
    });
    let fp = compile_story(focus).unwrap();
    let sharp = render(&fp.movie, &fp.assets, 0., [160, 100]).unwrap();
    let blurred = render(&fp.movie, &fp.assets, 48000., [160, 100]).unwrap();
    assert_ne!(sharp.data(), blurred.data());

    let dir = tempdir().unwrap();
    let path = dir.path().join("precomp.aiv");
    std::fs::write(&path, fp.encode().unwrap()).unwrap();
    let checked = check(&path, false).unwrap();
    assert!(
        checked
            .features
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f == "precomp2d")
    );
}

#[test]
fn rich_svg_gradients_and_clip_path_round_trip_and_security() {
    let rich_svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100">
        <defs>
            <linearGradient id="skyGrad" x1="0" y1="0" x2="0" y2="1">
                <stop offset="0%" stop-color="#FFAA44"/>
                <stop offset="100%" stop-color="#112266"/>
            </linearGradient>
            <clipPath id="circleClip">
                <circle cx="50" cy="50" r="40"/>
            </clipPath>
        </defs>
        <rect width="100" height="100" fill="url(#skyGrad)" clip-path="url(#circleClip)"/>
    </svg>"##;
    let p = compile_story(json!({
        "title": "RichSVG",
        "size": [100, 100],
        "art": [{"id": "sky", "svg": rich_svg}],
        "scenes": [{
            "duration": 1,
            "background": "#000000",
            "layers": [{"kind": "image", "asset": "sky", "center": [50, 50], "size": [100, 100]}]
        }]
    }))
    .unwrap();
    // Outside clip circle -> black background
    assert_eq!(rgb_at(&p, 0., [100, 100], 5, 5), [0, 0, 0]);
    // Inside clip circle top -> warm orange, bottom -> deep blue
    let top = rgb_at(&p, 0., [100, 100], 50, 20);
    let bot = rgb_at(&p, 0., [100, 100], 50, 80);
    assert!(
        top[0] > top[2] && bot[2] > bot[0],
        "top={top:?} bot={bot:?}"
    );

    let dir = tempdir().unwrap();
    let path = dir.path().join("rich.aiv");
    std::fs::write(&path, p.encode().unwrap()).unwrap();
    let checked = check(&path, false).unwrap();
    let feats = checked.features.as_array().unwrap();
    assert!(feats.iter().any(|f| f == "svg-rich"));

    // Negative SVG security cases must still be rejected
    for bad in [
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><rect width="10" height="10" fill="url(#missing)"/></svg>"##,
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><rect width="10" height="10" fill="url(https://evil.test/x)"/></svg>"##,
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><stop offset="0%" stop-color="#fff"/></svg>"##,
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><defs><linearGradient id="g"><stop offset="0%" stop-color="#fff"/></linearGradient></defs><rect width="10" height="10" clip-path="url(#g)"/></svg>"##,
    ] {
        assert!(aiv_assets::svg(bad.as_bytes()).is_err(), "{bad}");
    }
}

#[test]
fn cel_alpha_sequence_storyboard_and_cli_pack_validate() {
    let f1 = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><circle cx="20" cy="32" r="14" fill="#FF3322"/></svg>"##;
    let f2 = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><circle cx="44" cy="32" r="14" fill="#33FF44"/></svg>"##;
    let p = compile_story(json!({
        "title": "CelAlpha",
        "size": [128, 128],
        "fps": 24,
        "cels": [{
            "id": "spark",
            "fps": 4,
            "size": [64, 64],
            "loop": true,
            "frames": [f1, f2]
        }],
        "scenes": [{
            "duration": 2,
            "background": "#102040",
            "layers": [{"kind": "image", "asset": "spark", "center": [64, 64], "size": [128, 128]}]
        }]
    }))
    .unwrap();
    // Transparent corner preserves blue background!
    assert_eq!(rgb_at(&p, 0.0, [128, 128], 4, 4), [0x10, 0x20, 0x40]);
    // Frame 0 (t=0.05s) has red dot on left; frame 1 (t=0.30s) has green dot on right; loops at t=0.55s!
    assert_eq!(rgb_at(&p, 0.05, [128, 128], 40, 64), [0xFF, 0x33, 0x22]);
    assert_eq!(rgb_at(&p, 0.30, [128, 128], 88, 64), [0x33, 0xFF, 0x44]);
    assert_eq!(rgb_at(&p, 0.55, [128, 128], 40, 64), [0xFF, 0x33, 0x22]);

    let dir = tempdir().unwrap();
    let aiv_path = dir.path().join("cel.aiv");
    std::fs::write(&aiv_path, p.encode().unwrap()).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_aiv"))
        .args(["validate", aiv_path.to_str().unwrap(), "--strict", "--json"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{:?}", out);
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["valid"], true);
    assert!(
        report["required_features"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f == "cel_alpha")
    );

    // Also test CLI `aiv pack-cel` + `aiv import`
    let svg1 = dir.path().join("f1.svg");
    let svg2 = dir.path().join("f2.svg");
    let packed = dir.path().join("fx.aivcel");
    std::fs::write(&svg1, f1).unwrap();
    std::fs::write(&svg2, f2).unwrap();
    let pack = Command::new(env!("CARGO_BIN_EXE_aiv"))
        .args([
            "pack-cel",
            svg1.to_str().unwrap(),
            svg2.to_str().unwrap(),
            "--fps",
            "12",
            "--size",
            "64x64",
            "--loop",
            "--out",
            packed.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(pack.status.success(), "{:?}", pack);
    let info = aiv_assets::cel::inspect(&std::fs::read(&packed).unwrap()).unwrap();
    assert_eq!(info.size, [64, 64]);
    assert_eq!(info.frames, 2);
    assert!(info.looping);

    // Negative: corrupt cel bytes rejected
    let mut bad = std::fs::read(&packed).unwrap();
    bad[16..20].copy_from_slice(&4096u32.to_le_bytes()); // exceeds 1920 max width
    assert!(aiv_assets::cel::inspect(&bad).is_err());
}

#[test]
fn movie_level_audio_spans_cuts_and_dsp_is_seek_deterministic() {
    let p = compile_story(json!({
        "title": "MovieScore",
        "size": [160, 90],
        "audio": [
            {
                "sound": "pad",
                "at": 0.0,
                "duration": 3.0,
                "gain": 0.8,
                "loop": true,
                "duck": 0.7,
                "reverb": 0.4,
                "lowpass": 3200.0,
                "compress": 0.35
            }
        ],
        "scenes": [
            {"duration": 1.5, "background": "#101020", "layers": [{"kind": "circle", "radius": 10}]},
            {
                "duration": 1.5,
                "background": "#201020",
                "transition": "dissolve",
                "audio": [{"sound": "chime", "at": 0.2, "gain": 0.9, "voice": true}],
                "layers": [{"kind": "circle", "radius": 10}]
            }
        ]
    }))
    .unwrap();

    let waves = aiv_audio::sources(&p.movie, &p.assets).unwrap();
    // Audio continues seamlessly across the scene boundary at 1.5s (tick 72000)
    let mut across_cut = vec![0i16; 4096 * 2];
    aiv_audio::mix_into(&p.movie, &waves, 70000, &mut across_cut);
    let energy: i64 = across_cut.iter().map(|&s| i64::from(s).abs()).sum();
    assert!(
        energy > 100_000,
        "expected continuous score across scene cut"
    );

    // Exact seek determinism: rendering from tick 0..48000 vs directly seeking to 24000
    let mut full = vec![0i16; 48000 * 2];
    aiv_audio::mix_into(&p.movie, &waves, 0, &mut full);
    let mut sought = vec![0i16; 4096 * 2];
    aiv_audio::mix_into(&p.movie, &waves, 24000, &mut sought);
    assert_eq!(&full[24000 * 2..(24000 + 4096) * 2], &sought[..]);

    let dir = tempdir().unwrap();
    let path = dir.path().join("score.aiv");
    std::fs::write(&path, p.encode().unwrap()).unwrap();
    let checked = check(&path, false).unwrap();
    assert!(
        checked
            .features
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f == "movie_audio")
    );
}

#[test]
fn invalid_cinema_2d_constructs_rejected() {
    let base = "AIV 1.0\nTitle: \"Bad\"\nSize: 100x100\nFPS: 24\nDuration: 2s\n";
    for bad_body in [
        // Invalid bezier x outside [0, 1]
        "Scene s from 0s to 2s\nObject a circle\nCenter: 50,50\nRadius: 10px\nColor: #FFFFFF\nEnd\nMove a from 50,50 to 80,50 from 0s to 1s ease bezier(-0.2,0,1,1)\nEnd",
        // Step out of bounds
        "Scene s from 0s to 2s\nObject a circle\nCenter: 50,50\nRadius: 10px\nColor: #FFFFFF\nStep: 25\nEnd\nEnd",
        // Composite on non-group
        "Scene s from 0s to 2s\nObject a circle\nCenter: 50,50\nRadius: 10px\nColor: #FFFFFF\nComposite: true\nEnd\nEnd",
        // Fx on non-composite group
        "Scene s from 0s to 2s\nObject g group\nCenter: 50,50\nFx: {\"blur\":4}\nEnd\nEnd",
        // Self-ancestor composite mask
        "Scene s from 0s to 2s\nObject g group\nCenter: 0,0\nComposite: true\nEnd\nObject c circle\nParent: g\nCenter: 50,50\nRadius: 10px\nColor: #FFFFFF\nMask: g\nEnd\nEnd",
        // Invalid highpass >= lowpass
        "Clip bg from 0s to 1s mix {\"highpass\":4000,\"lowpass\":2000}\nScene s from 0s to 2s\nEnd",
        // Invalid reverb > 1
        "Clip bg from 0s to 1s mix {\"reverb\":1.5}\nScene s from 0s to 2s\nEnd",
        // Invalid bloom > 1
        "Scene s from 0s to 2s\nGrade: {\"bloom\":2.0}\nEnd",
    ] {
        let src = format!("{base}{bad_body}\n");
        assert!(parse(&src).is_err(), "expected error for:\n{src}");
    }

    // Legacy RC55 files must still open cleanly without regressions
    let legacy = open(std::path::Path::new("../../examples/output/sunrise.aiv")).unwrap();
    assert_eq!(legacy.movie.scenes.len(), 1);
}

#[test]
fn cinema_harbor_showcase_round_trip() {
    let aiv_path = std::path::Path::new("../../examples/output/cinema_harbor.aiv");
    let checked = check(aiv_path, true).unwrap();
    let feats: Vec<&str> = checked
        .features
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|v| v.as_str())
        .collect();
    for required in [
        "motion2d",
        "precomp2d",
        "svg-rich",
        "cel_alpha",
        "movie_audio",
    ] {
        assert!(
            feats.contains(&required),
            "expected feature {required} in {feats:?}"
        );
    }

    let doc = open(aiv_path).unwrap();
    let f4 = render(&doc.movie, &doc.assets, 5.2 * 48000., [320, 180]).unwrap();
    let f5 = render(&doc.movie, &doc.assets, 6.8 * 48000., [320, 180]).unwrap();
    assert_ne!(
        f4.data(),
        f5.data(),
        "rack-focus close-up must evolve between 5.2s and 6.8s"
    );
    // Regression check for blur edge clamping: bottom-right mountain border must stay dark,
    // not bleed bright orange sky through a zero-padded blur edge.
    let px = f4.pixel(300, 179).unwrap();
    assert!(
        px.red() < 90 && px.green() < 90,
        "expected dark blurred mountain at viewport bottom edge, got {px:?}"
    );
}
