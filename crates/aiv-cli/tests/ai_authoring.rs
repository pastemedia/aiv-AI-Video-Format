use aiv_compiler::{check, lint, open, patch, story};
use aiv_render_cpu::render;
use serde_json::{Value, json};
use std::io::Write;
use std::process::{Command, Stdio};
use tempfile::tempdir;

#[test]
fn cinema_macros_and_llm_prose_extraction() {
    let raw_board = json!({
        "title": "MacroDemo",
        "size": [320, 180],
        "fps": 24,
        "scenes": [{
            "id": "shot1",
            "duration": 3.0,
            "background": "#0B132B",
            "cinemaStyle": "klaus",
            "rackFocus": {"from": "fgGroup", "to": "bgProp", "at": 1.0, "duration": 1.0, "blur": 8.0},
            "layers": [
                {
                    "id": "bgProp",
                    "kind": "circle",
                    "center": [240, 90],
                    "radius": 26,
                    "color": "#FFD26A",
                    "lighting": "glow-warm",
                    "depth": 10
                },
                {
                    "id": "fgGroup",
                    "kind": "group",
                    "center": [95, 100],
                    "lighting": "klaus-warm",
                    "stepFrames": 2,
                    "depth": 30
                },
                {
                    "id": "body",
                    "kind": "rect",
                    "parent": "fgGroup",
                    "center": [0, 10],
                    "size": [48, 60],
                    "color": "#D44D4D",
                    "depth": 30
                },
                {
                    "id": "head",
                    "kind": "circle",
                    "parent": "fgGroup",
                    "center": [0, -32],
                    "radius": 20,
                    "color": "#FBD3B0",
                    "depth": 32
                }
            ]
        }]
    });

    // Simulate a chatty general-purpose AI reply (Gemini/Claude/ChatGPT) wrapping JSON in prose + fences.
    let chat_reply = format!(
        "Sure! Here is your cinema 2D storyboard:\n\n```json\n{}\n```\n\nLet me know if you want to tweak the lighting!",
        serde_json::to_string_pretty(&raw_board).unwrap()
    );
    let p = story::compile(&chat_reply, |_| panic!("unexpected external asset")).unwrap();
    let f_early = render(&p.movie, &p.assets, 0.3 * 48000., [320, 180]).unwrap();
    let f_late = render(&p.movie, &p.assets, 2.5 * 48000., [320, 180]).unwrap();
    assert_ne!(
        f_early.data(),
        f_late.data(),
        "rackFocus macro must pull focus between early and late timestamps"
    );
    // Also verify raw prose + JSON without fences extracts cleanly
    let prose_only = format!("Here is the JSON you requested:\n{}\nEnjoy!", raw_board);
    assert!(story::compile(&prose_only, |_| panic!("unexpected")).is_ok());

    // Negative: conflicting cinemaStyle + grade, unknown lighting, bad rackFocus target
    for bad in [
        json!({
            "title": "Bad1",
            "scenes": [{"duration": 2, "cinemaStyle": "klaus", "grade": {"filter": "noir"}, "layers": [{"kind": "circle", "radius": 10}]}]
        }),
        json!({
            "title": "Bad2",
            "scenes": [{"duration": 2, "cinemaStyle": "unknown_look", "layers": [{"kind": "circle", "radius": 10}]}]
        }),
        json!({
            "title": "Bad3",
            "scenes": [{"duration": 2, "layers": [{"kind": "circle", "radius": 10, "lighting": "disco"}]}]
        }),
        json!({
            "title": "Bad4",
            "scenes": [{"duration": 2, "rackFocus": {"from": "a", "to": "missing", "at": 0.5}, "layers": [{"id": "a", "kind": "circle", "radius": 10}]}]
        }),
    ] {
        assert!(
            story::compile(&bad.to_string(), |_| panic!("unexpected")).is_err(),
            "expected rejection for {bad}"
        );
    }
}

#[test]
fn spatial_linter_checks_clean_showcase_and_catches_flaws() {
    // 1. Clean showcase passes without rig gaps, text clipping, or offscreen layers.
    let showcase = open(std::path::Path::new(
        "../../examples/output/cinema_harbor.aiv",
    ))
    .unwrap();
    let clean = lint::lint(&showcase);
    assert!(
        clean.issues.is_empty(),
        "expected cinema_harbor.aiv to lint cleanly, got: {:?}",
        clean.issues
    );

    // 2. Deliberately flawed scene: floating head inside composite group, clipped title, offscreen dot.
    let flawed = story::compile(
        &json!({
            "title": "Flawed",
            "size": [320, 180],
            "scenes": [{
                "id": "s1",
                "duration": 2.0,
                "layers": [
                    {"id": "rig", "kind": "group", "composite": true, "center": [160, 100]},
                    {"id": "torso", "kind": "rect", "parent": "rig", "center": [0, 20], "size": [40, 40], "color": "#AA4444"},
                    {"id": "floatingHead", "kind": "circle", "parent": "rig", "center": [0, -60], "pivot": [0, 15], "radius": 15, "color": "#FFE0C0"},
                    {"id": "clippedTitle", "kind": "text", "text": "WAY TOO CLOSE TO EDGE", "center": [20, 10], "font": 32, "color": "#FFFFFF"},
                    {"id": "lostDot", "kind": "circle", "center": [500, 500], "radius": 10, "color": "#FF0000"}
                ]
            }]
        })
        .to_string(),
        |_| panic!("unexpected"),
    )
    .unwrap();
    let report = lint::lint(&flawed);
    let codes: Vec<&str> = report.issues.iter().map(|i| i.code.as_str()).collect();
    assert!(codes.contains(&"DISCONNECTED_RIG_PART"), "codes: {codes:?}");
    assert!(codes.contains(&"TEXT_EDGE_CLIP"), "codes: {codes:?}");
    assert!(codes.contains(&"OFFSCREEN_LAYER"), "codes: {codes:?}");
}

#[test]
fn contact_sheet_and_layout_inspector_cli() {
    let dir = tempdir().unwrap();
    let sheet_path = dir.path().join("review.png");
    let out = Command::new(env!("CARGO_BIN_EXE_aiv"))
        .args([
            "sheet",
            "../../examples/output/cinema_harbor.aiv",
            "--out",
            sheet_path.to_str().unwrap(),
            "--samples",
            "6",
            "--cols",
            "3",
            "--tile-size",
            "213x120",
            "--overlay",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(out.status.success(), "{:?}", out);
    let meta: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(meta["valid"], true);
    assert_eq!(meta["panels"].as_array().unwrap().len(), 6);
    assert!(aiv_assets::is_png(&std::fs::read(&sheet_path).unwrap()));

    // Inspect frame layout via CLI
    let insp = Command::new(env!("CARGO_BIN_EXE_aiv"))
        .args([
            "inspect",
            "../../examples/output/cinema_harbor.aiv",
            "--layout",
            "2.0s",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(insp.status.success(), "{:?}", insp);
    let layout: Value = serde_json::from_slice(&insp.stdout).unwrap();
    assert_eq!(layout["scene_id"], "harbor_release");
    assert!(layout["nodes"].as_array().unwrap().len() >= 10);
}

#[test]
fn semantic_patch_on_aiv_and_storyboard_json() {
    let dir = tempdir().unwrap();
    let aiv_path = dir.path().join("base.aiv");
    let patched_path = dir.path().join("patched.aiv");
    let p = story::compile(
        &json!({
            "title": "PatchTest",
            "size": [200, 120],
            "scenes": [{
                "id": "main",
                "duration": 2.0,
                "background": "#101828",
                "layers": [
                    {"id": "orb", "kind": "circle", "center": [100, 60], "radius": 24, "color": "#44AAFF"}
                ]
            }]
        })
        .to_string(),
        |_| panic!("unexpected"),
    )
    .unwrap();
    std::fs::write(&aiv_path, p.encode().unwrap()).unwrap();
    let base_hash = aiv_container::hash(p.source.as_bytes());

    let patch_file = dir.path().join("patch.json");
    std::fs::write(
        &patch_file,
        serde_json::to_vec_pretty(&json!({
            "version": 1,
            "base_source_sha256": base_hash,
            "ops": [
                {"op": "set_object", "scene": "main", "object": "orb", "property": "Color", "value": "#FF8833"},
                {"op": "set_object", "scene": "main", "object": "orb", "property": "Fx", "value": {"glow": {"radius": 10.0, "intensity": 1.0, "threshold": 0.2}}},
                {"op": "set_scene", "scene": "main", "property": "Grade", "value": {"filter": "golden", "bloom": 0.3}},
                {"op": "add_track", "scene": "main", "object": "orb", "property": "Blur", "from": 0, "to": 6, "start": "0.5s", "end": "1.5s", "ease": "ease-in-out"}
            ]
        }))
        .unwrap(),
    )
    .unwrap();

    let run = Command::new(env!("CARGO_BIN_EXE_aiv"))
        .args([
            "patch",
            aiv_path.to_str().unwrap(),
            "--patch",
            patch_file.to_str().unwrap(),
            "--out",
            patched_path.to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert!(run.status.success(), "{:?}", run);
    let report: Value = serde_json::from_slice(&run.stdout).unwrap();
    assert_eq!(report["valid"], true);
    assert_eq!(report["patch"]["ops_applied"], 4);
    assert!(check(&patched_path, true).is_ok());

    // Negative: stale hash rejected
    let stale_file = dir.path().join("stale.json");
    std::fs::write(
        &stale_file,
        serde_json::to_vec(&json!({
            "version": 1,
            "base_source_sha256": "0000000000000000000000000000000000000000000000000000000000000000",
            "ops": [{"op": "set_object", "scene": "main", "object": "orb", "property": "Color", "value": "#FFFFFF"}]
        }))
        .unwrap(),
    )
    .unwrap();
    let bad = Command::new(env!("CARGO_BIN_EXE_aiv"))
        .args([
            "patch",
            aiv_path.to_str().unwrap(),
            "--patch",
            stale_file.to_str().unwrap(),
            "--dry-run",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(!bad.status.success());

    // RFC 6902 JSON Patch on storyboard JSON
    let raw_story = json!({"title": "Board", "scenes": [{"duration": 2, "layers": [{"kind": "circle", "radius": 10}]}]}).to_string();
    let sh = aiv_container::hash(raw_story.as_bytes());
    let (updated_story, new_sh) = patch::patch_storyboard(
        &raw_story,
        &sh,
        &[patch::JsonPatchOp {
            op: "replace".into(),
            path: "/title".into(),
            value: Some(json!("Board v2")),
        }],
    )
    .unwrap();
    assert_ne!(sh, new_sh);
    assert!(updated_story.contains("Board v2"));
}

#[test]
fn sprite_sheet_chroma_key_pack_cel() {
    let dir = tempdir().unwrap();
    // Create a 64x64 2x2 sprite sheet on pure green screen (#00FF00) with a red square in the center of each 32x32 cell.
    let mut sheet = tiny_skia::Pixmap::new(64, 64).unwrap();
    sheet.fill(tiny_skia::Color::from_rgba8(0, 255, 0, 255));
    for cell_y in 0..2 {
        for cell_x in 0..2 {
            for y in 10..22 {
                for x in 10..22 {
                    let px = (cell_x * 32 + x) as usize;
                    let py = (cell_y * 32 + y) as usize;
                    let idx = 4 * (py * 64 + px);
                    sheet.data_mut()[idx..idx + 4].copy_from_slice(&[220, 40, 40, 255]);
                }
            }
        }
    }
    let sheet_png = dir.path().join("sheet.png");
    let out_cel = dir.path().join("fx.aivcel");
    std::fs::write(&sheet_png, sheet.encode_png().unwrap()).unwrap();

    let out = Command::new(env!("CARGO_BIN_EXE_aiv"))
        .args([
            "pack-cel",
            sheet_png.to_str().unwrap(),
            "--sheet",
            "2x2",
            "--chroma-key",
            "#00FF00",
            "--tolerance",
            "45",
            "--fps",
            "12",
            "--loop",
            "--out",
            out_cel.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(out.status.success(), "{:?}", out);
    let cel_bytes = std::fs::read(&out_cel).unwrap();
    let info = aiv_assets::cel::inspect(&cel_bytes).unwrap();
    assert_eq!(info.size, [32, 32]);
    assert_eq!(info.frames, 4);
    assert!(info.looping);
    let f0 = aiv_assets::cel::frame_by_index(&cel_bytes, 0).unwrap();
    // Green-screen corner must now be fully transparent, while red center stays opaque!
    assert_eq!(f0.pixel(1, 1).unwrap().alpha(), 0);
    assert_eq!(f0.pixel(16, 16).unwrap().alpha(), 255);
    assert!(f0.pixel(16, 16).unwrap().red() > 200);

    // Negative: non-divisible grid rejected
    let bad_out = dir.path().join("bad.aivcel");
    let bad = Command::new(env!("CARGO_BIN_EXE_aiv"))
        .args([
            "pack-cel",
            sheet_png.to_str().unwrap(),
            "--sheet",
            "3x2",
            "--out",
            bad_out.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(!bad.status.success());
}

#[test]
fn mcp_server_closed_loop_and_modular_prompts() {
    // 1. Modular CLI prompts & examples
    for args in [
        vec!["story", "--prompt"],
        vec!["story", "--prompt", "cinema"],
        vec!["story", "--prompt", "directions"],
        vec!["story", "--schema"],
        vec!["story", "--example", "cinema"],
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_aiv"))
            .args(&args)
            .output()
            .unwrap();
        assert!(out.status.success(), "failed for {args:?}: {:?}", out);
        assert!(!out.stdout.is_empty());
    }

    // 2. Spawn `aiv mcp --root <tempdir>` and exercise the full AI authoring loop over stdio!
    let dir = tempdir().unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_aiv"))
        .args(["mcp", "--root", dir.path().to_str().unwrap()])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();

    let requests = vec![
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}}),
        json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
        json!({"jsonrpc": "2.0", "id": 3, "method": "resources/read", "params": {"uri": "aiv://prompts/cinema"}}),
        json!({"jsonrpc": "2.0", "id": 4, "method": "prompts/get", "params": {"name": "author_cinema_2d", "arguments": {"brief": "Moonlit harbor"}}}),
        json!({
            "jsonrpc": "2.0",
            "id": 5,
            "method": "tools/call",
            "params": {
                "name": "aiv_compile_story",
                "arguments": {
                    "out": "demo.aiv",
                    "poster": true,
                    "provenance": {"generator": "gemini-test", "mode": "mcp"},
                    "storyboard": {
                        "title": "McpShort",
                        "size": [320, 180],
                        "fps": 24,
                        "scenes": [{
                            "id": "s1",
                            "duration": 2.0,
                            "cinemaStyle": "ghibli",
                            "layers": [
                                {"id": "sun", "kind": "circle", "center": [160, 90], "radius": 30, "color": "#FFE08A", "lighting": "glow-warm"}
                            ]
                        }]
                    }
                }
            }
        }),
        json!({"jsonrpc": "2.0", "id": 6, "method": "tools/call", "params": {"name": "aiv_lint", "arguments": {"file": "demo.aiv"}}}),
        json!({"jsonrpc": "2.0", "id": 7, "method": "tools/call", "params": {"name": "aiv_inspect_frame", "arguments": {"file": "demo.aiv", "at": 1.0}}}),
        json!({"jsonrpc": "2.0", "id": 8, "method": "tools/call", "params": {"name": "aiv_render_contact_sheet", "arguments": {"file": "demo.aiv", "samples": 4, "cols": 2, "tile_size": "160x90", "overlay": true, "out": "sheet.png"}}}),
        // Security check: path traversal outside --root must fail cleanly with isError: true
        json!({"jsonrpc": "2.0", "id": 9, "method": "tools/call", "params": {"name": "aiv_validate", "arguments": {"file": "../escape.aiv"}}}),
    ];

    {
        let stdin = child.stdin.as_mut().unwrap();
        for req in &requests {
            writeln!(stdin, "{req}").unwrap();
        }
    }
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "{:?}", output);
    let responses: Vec<Value> = String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(
        responses.len(),
        9,
        "expected 9 responses (notification produces none)"
    );
    assert_eq!(responses[0]["result"]["serverInfo"]["name"], "omega-aiv");
    assert_eq!(
        responses[1]["result"]["tools"].as_array().unwrap().len(),
        12
    );
    assert!(
        responses[2]["result"]["contents"][0]["text"]
            .as_str()
            .unwrap()
            .contains("cinemaStyle")
    );
    assert!(
        responses[3]["result"]["messages"][0]["content"]["text"]
            .as_str()
            .unwrap()
            .contains("Moonlit harbor")
    );

    // Compile response includes SHA-256 and clean lint
    let compile_payload: Value = serde_json::from_str(
        responses[4]["result"]["content"][0]["text"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(compile_payload["ok"], true);
    assert!(compile_payload["source_sha256"].as_str().unwrap().len() == 64);

    // Contact sheet returns both text metadata and a base64 PNG image content block!
    let sheet_blocks = responses[7]["result"]["content"].as_array().unwrap();
    assert_eq!(sheet_blocks.len(), 2);
    assert_eq!(sheet_blocks[1]["type"], "image");
    assert_eq!(sheet_blocks[1]["mimeType"], "image/png");
    assert!(!sheet_blocks[1]["data"].as_str().unwrap().is_empty());

    // Path traversal blocked
    assert_eq!(responses[8]["result"]["isError"], true);
}

#[test]
fn nle_fcpxml_and_otio_export() {
    let dir = tempdir().unwrap();
    let fcpxml_path = dir.path().join("harbor.fcpxml");
    let otio_path = dir.path().join("harbor.otio");

    // 1. Timeline-only exports of the 2-scene cinema showcase
    let out_fcp = Command::new(env!("CARGO_BIN_EXE_aiv"))
        .args([
            "render",
            "../../examples/output/cinema_harbor.aiv",
            "--out",
            fcpxml_path.to_str().unwrap(),
            "--timeline-only",
        ])
        .output()
        .unwrap();
    assert!(out_fcp.status.success(), "{:?}", out_fcp);
    let xml = std::fs::read_to_string(&fcpxml_path).unwrap();
    assert!(xml.contains("<!DOCTYPE fcpxml>"));
    assert!(xml.contains("<fcpxml version=\"1.10\">"));
    assert!(xml.contains("harbor_release"));
    assert!(xml.contains("skyward_closeup"));
    assert!(xml.contains("<transition name=\"dissolve\""));
    assert!(xml.contains("<marker "));
    assert!(xml.contains("role=\"music\""));
    assert!(xml.contains("role=\"dialogue\""));

    let out_otio = Command::new(env!("CARGO_BIN_EXE_aiv"))
        .args([
            "render",
            "../../examples/output/cinema_harbor.aiv",
            "--out",
            otio_path.to_str().unwrap(),
            "--timeline-only",
        ])
        .output()
        .unwrap();
    assert!(out_otio.status.success(), "{:?}", out_otio);
    let otio: Value = serde_json::from_slice(&std::fs::read(&otio_path).unwrap()).unwrap();
    assert_eq!(otio["OTIO_SCHEMA"], "Timeline.1");
    let tracks = otio["tracks"]["children"].as_array().unwrap();
    assert_eq!(
        tracks.len(),
        3,
        "expected V1 + A1 movie score + A2 scene SFX"
    );
    assert_eq!(tracks[0]["kind"], "Video");
    assert_eq!(tracks[1]["kind"], "Audio");
    assert_eq!(tracks[2]["kind"], "Audio");
    assert!(
        tracks[0]["children"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["OTIO_SCHEMA"] == "Transition.1" && c["transition_type"] == "SMPTE_Dissolve")
    );

    // 2. Full-media NLE export on a short 0.5s scene verifies master MP4 + WAV stem generation
    let mini_aiv = dir.path().join("mini.aiv");
    let mini_otio = dir.path().join("mini.otio");
    let mini_proj = story::compile(
        &json!({
            "title": "MiniNLE",
            "size": [160, 90],
            "fps": 24,
            "audio": [{"sound": "chime", "at": 0.0, "duration": 0.5, "gain": 0.6}],
            "scenes": [{
                "id": "only",
                "duration": 0.5,
                "layers": [{"id": "dot", "kind": "circle", "center": [80, 45], "radius": 18, "color": "#FFD26A"}]
            }]
        })
        .to_string(),
        |_| panic!("unexpected"),
    )
    .unwrap();
    std::fs::write(&mini_aiv, mini_proj.encode().unwrap()).unwrap();
    let full_nle = Command::new(env!("CARGO_BIN_EXE_aiv"))
        .args([
            "render",
            mini_aiv.to_str().unwrap(),
            "--out",
            mini_otio.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(full_nle.status.success(), "{:?}", full_nle);
    assert!(dir.path().join("mini_media/mini.mp4").exists());
    assert!(dir.path().join("mini_media/mini_mix.wav").exists());
}

#[test]
fn ingest_voice_captions_sheet_and_provenance() {
    let dir = tempdir().unwrap();
    let assets_dir = dir.path().join("assets");

    // 1. Create a tiny valid 48kHz stereo WAV + Whisper word-level JSON captions
    let src_wav = dir.path().join("raw_voice.wav");
    let mini = story::compile(
        &json!({
            "title": "Seed",
            "size": [64, 64],
            "audio": [{"sound": "chime", "at": 0.0, "duration": 1.0, "gain": 0.6}],
            "scenes": [{"duration": 1.0, "layers": [{"kind": "circle", "radius": 8}]}]
        })
        .to_string(),
        |_| panic!("unexpected"),
    )
    .unwrap();
    let mut f = std::fs::File::create(&src_wav).unwrap();
    aiv_audio::write_wav(&mini.movie, &mini.assets, &mut f).unwrap();

    let whisper_json = dir.path().join("words.json");
    std::fs::write(
        &whisper_json,
        serde_json::to_vec(&json!({
            "words": [
                {"word": "Follow", "start": 0.05, "end": 0.25},
                {"word": "the", "start": 0.26, "end": 0.35},
                {"word": "lantern.", "start": 0.36, "end": 0.85}
            ]
        }))
        .unwrap(),
    )
    .unwrap();

    let voice_out = Command::new(env!("CARGO_BIN_EXE_aiv"))
        .args([
            "ingest",
            "voice",
            src_wav.to_str().unwrap(),
            "--alias",
            "narrator",
            "--speaker",
            "Aya",
            "--captions",
            whisper_json.to_str().unwrap(),
            "--generator",
            "tts-local",
            "--model",
            "kokoro-v1",
            "--out-dir",
            assets_dir.to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert!(voice_out.status.success(), "{:?}", voice_out);
    let vr: Value = serde_json::from_slice(&voice_out.stdout).unwrap();
    assert_eq!(vr["ok"], true);
    assert_eq!(vr["captions_count"], 1);
    assert_eq!(vr["caption_layers"][0]["text"], "Follow the lantern.");
    assert_eq!(vr["dialogue"]["speaker"], "Aya");
    assert!(assets_dir.join("narrator.wav").exists());

    // 2. Create a 64x64 2x2 sprite sheet with solid #12D830 background and test --auto-key!
    let mut sheet = tiny_skia::Pixmap::new(64, 64).unwrap();
    sheet.fill(tiny_skia::Color::from_rgba8(0x12, 0xD8, 0x30, 255));
    for cy in 0..2 {
        for cx in 0..2 {
            for y in 10..22 {
                for x in 10..22 {
                    let idx = 4 * ((cy * 32 + y) * 64 + (cx * 32 + x));
                    sheet.data_mut()[idx..idx + 4].copy_from_slice(&[240, 80, 40, 255]);
                }
            }
        }
    }
    let sheet_png = dir.path().join("auto_sheet.png");
    std::fs::write(&sheet_png, sheet.encode_png().unwrap()).unwrap();

    let sheet_out = Command::new(env!("CARGO_BIN_EXE_aiv"))
        .args([
            "ingest",
            "sheet",
            sheet_png.to_str().unwrap(),
            "--alias",
            "flameLoop",
            "--grid",
            "2x2",
            "--auto-key",
            "--fps",
            "12",
            "--loop",
            "--generator",
            "imagen",
            "--out-dir",
            assets_dir.to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert!(sheet_out.status.success(), "{:?}", sheet_out);
    let sr: Value = serde_json::from_slice(&sheet_out.stdout).unwrap();
    assert_eq!(sr["ok"], true);
    assert_eq!(sr["keyed_color"], "#12D830");
    assert_eq!(sr["frames"], 4);
    let cel_bytes = std::fs::read(assets_dir.join("flameLoop.aivcel")).unwrap();
    let f0 = aiv_assets::cel::frame_by_index(&cel_bytes, 0).unwrap();
    assert_eq!(f0.pixel(1, 1).unwrap().alpha(), 0);
    assert_eq!(f0.pixel(16, 16).unwrap().alpha(), 255);

    // 3. Build consolidated PROV provenance manifest and embed into a compiled .aiv!
    let prov_path = dir.path().join("prov.json");
    let prov_out = Command::new(env!("CARGO_BIN_EXE_aiv"))
        .args([
            "ingest",
            "provenance",
            assets_dir.join("narrator.wav").to_str().unwrap(),
            assets_dir.join("flameLoop.aivcel").to_str().unwrap(),
            "--generator",
            "gemini+imagen",
            "--out",
            prov_path.to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert!(prov_out.status.success(), "{:?}", prov_out);

    let board_path = dir.path().join("film.json");
    let film_aiv = dir.path().join("film.aiv");
    std::fs::write(
        &board_path,
        serde_json::to_vec(&json!({
            "title": "IngestedFilm",
            "size": [320, 180],
            "fps": 24,
            "audio": [vr["audio_cue"]],
            "scenes": [{
                "id": "s1",
                "duration": 1.0,
                "layers": [
                    {"id": "fx", "kind": "image", "asset": "flameLoop", "center": [160, 90], "size": [64, 64]}
                ]
            }]
        }))
        .unwrap(),
    )
    .unwrap();
    let build = Command::new(env!("CARGO_BIN_EXE_aiv"))
        .args([
            "story",
            board_path.to_str().unwrap(),
            "--assets",
            assets_dir.to_str().unwrap(),
            "--provenance",
            prov_path.to_str().unwrap(),
            "--out",
            film_aiv.to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert!(build.status.success(), "{:?}", build);
    let insp_prov = Command::new(env!("CARGO_BIN_EXE_aiv"))
        .args(["inspect", film_aiv.to_str().unwrap(), "--provenance"])
        .output()
        .unwrap();
    assert!(insp_prov.status.success(), "{:?}", insp_prov);
    let prov_doc: Value = serde_json::from_slice(&insp_prov.stdout).unwrap();
    assert_eq!(prov_doc["generator"], "gemini+imagen");
    assert_eq!(prov_doc["assets"].as_array().unwrap().len(), 2);

    // Negative: invalid alias rejected
    let bad = Command::new(env!("CARGO_BIN_EXE_aiv"))
        .args([
            "ingest",
            "voice",
            src_wav.to_str().unwrap(),
            "--alias",
            "123bad",
            "--out-dir",
            assets_dir.to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert!(!bad.status.success());
}

#[test]
fn agent_skill_print_and_install() {
    let printed = Command::new(env!("CARGO_BIN_EXE_aiv"))
        .args(["skill", "--print"])
        .output()
        .unwrap();
    assert!(printed.status.success(), "{:?}", printed);
    let text = String::from_utf8(printed.stdout).unwrap();
    assert!(text.starts_with("---\nname: omega-aiv\n"));

    let dir = tempdir().unwrap();
    let install = Command::new(env!("CARGO_BIN_EXE_aiv"))
        .args(["skill", "--install", dir.path().to_str().unwrap()])
        .output()
        .unwrap();
    assert!(install.status.success(), "{:?}", install);
    assert!(dir.path().join("omega-aiv/SKILL.md").exists());
    assert!(
        dir.path()
            .join("omega-aiv/references/cinema-recipes.md")
            .exists()
    );
    assert!(
        dir.path()
            .join("omega-aiv/references/mcp-and-nle.md")
            .exists()
    );
}
