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
        20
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
        4,
        "expected V1 + A1/A2 overlapping movie audio + A3 scene SFX"
    );
    assert_eq!(tracks[0]["kind"], "Video");
    assert_eq!(tracks[1]["kind"], "Audio");
    assert_eq!(tracks[2]["kind"], "Audio");
    assert_eq!(tracks[3]["kind"], "Audio");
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

#[test]
fn cinema_macros_on_components_and_rigs() {
    // Positive: lighting preset, stepFrames, and rackFocus on component + rig auto-enable composite
    // and expand lighting inside components[].layers as well.
    let story_val = json!({
        "title": "CinemaComponents",
        "size": [320, 180],
        "fps": 24,
        "art": [
            {"id": "torso", "svg": "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 80 100'><rect width='80' height='100' rx='10' fill='#C94B4B'/></svg>"},
            {"id": "orb", "svg": "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 40 40'><circle cx='20' cy='20' r='16' fill='#FFE48A'/></svg>"}
        ],
        "rigs": [{
            "id": "simpleRig",
            "svg": "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 80 80'><g id='base'><rect x='20' y='30' width='40' height='40' fill='#3B6AA0'/></g><g id='top'><circle cx='40' cy='20' r='14' fill='#F2C49B'/></g></svg>",
            "joints": {"top": {"at": [40, 30], "parent": "base", "motion": "nod"}}
        }],
        "components": [{
            "id": "hero",
            "layers": [
                {"id": "body", "kind": "image", "asset": "torso", "center": [0, 10], "size": [60, 75]},
                {"id": "lamp", "kind": "image", "asset": "orb", "center": [24, -10], "size": [24, 24], "lighting": "glow-warm"}
            ]
        }],
        "scenes": [{
            "id": "s1",
            "duration": 2.0,
            "cinemaStyle": "klaus",
            "rackFocus": {"from": "heroInst", "to": "rigInst", "at": 0.5, "duration": 0.8, "blur": 6.0},
            "layers": [
                {"id": "heroInst", "kind": "component", "component": "hero", "center": [100, 95], "stepFrames": 2, "lighting": "klaus-warm"},
                {"id": "rigInst", "kind": "rig", "rig": "simpleRig", "center": [220, 95], "lighting": "cel-ink"}
            ]
        }]
    });
    let proj = story::compile(&story_val.to_string(), |_| panic!("unexpected asset")).unwrap();
    let scene = &proj.movie.scenes[0];
    let hero_node = scene.nodes.iter().find(|n| n.id == "heroInst").unwrap();
    assert!(
        hero_node.composite,
        "component with lighting/rackFocus must auto-composite"
    );
    assert!(hero_node.fx.is_some());
    assert_eq!(hero_node.step_frames, Some(2));
    assert!(hero_node.tracks.contains_key("blur"));

    let lamp_node = scene
        .nodes
        .iter()
        .find(|n| n.id == "heroInst__lamp")
        .unwrap();
    assert!(
        lamp_node.fx.is_some(),
        "lighting inside components[] must expand"
    );

    let rig_node = scene.nodes.iter().find(|n| n.id == "rigInst").unwrap();
    assert!(
        rig_node.composite,
        "rig with lighting/rackFocus must auto-composite"
    );
    assert!(rig_node.fx.is_some());

    // Negative: conflicting lighting + fx inside components[].layers must fail.
    let bad = json!({
        "title": "BadCompLight",
        "size": [320, 180],
        "components": [{
            "id": "c",
            "layers": [{
                "id": "a", "kind": "circle", "radius": 10, "color": "#FFFFFF",
                "lighting": "glow-warm", "fx": {"blur": 2.0}
            }]
        }],
        "scenes": [{
            "id": "s1", "duration": 1.0,
            "layers": [{"id": "inst", "kind": "component", "component": "c", "center": [160, 90]}]
        }]
    });
    assert!(story::compile(&bad.to_string(), |_| panic!("unexpected")).is_err());
}

#[test]
fn component_part_overrides_positive_and_negative() {
    let story_val = json!({
        "title": "OverrideShowcase",
        "size": [320, 180],
        "fps": 24,
        "art": [
            {"id": "bodyArt", "svg": "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 80 100'><rect width='80' height='100' fill='#B43E44'/></svg>"},
            {"id": "headArt", "svg": "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 60 60'><circle cx='30' cy='30' r='26' fill='#F8CCA8'/></svg>"},
            {"id": "hatArt", "svg": "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 60 30'><rect width='60' height='30' rx='6' fill='#2A3B6A'/></svg>"},
            {"id": "lanternA", "svg": "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 40 40'><circle cx='20' cy='20' r='16' fill='#FFB84D'/></svg>"},
            {"id": "lanternB", "svg": "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 40 40'><circle cx='20' cy='20' r='16' fill='#66E0FF'/></svg>"}
        ],
        "components": [
            {
                "id": "actor",
                "layers": [
                    {"id": "body", "kind": "image", "asset": "bodyArt", "center": [0, 16], "size": [60, 75], "depth": 10},
                    {"id": "head", "kind": "image", "asset": "headArt", "center": [0, -28], "pivot": [0, 18], "size": [48, 48], "depth": 12},
                    {"id": "hat", "kind": "image", "parent": "head", "asset": "hatArt", "center": [0, -24], "size": [48, 24], "depth": 14},
                    {"id": "prop", "kind": "image", "asset": "lanternA", "center": [38, 0], "size": [28, 28], "depth": 16}
                ]
            },
            {
                "id": "stage",
                "layers": [
                    {"id": "lead", "kind": "component", "component": "actor", "center": [0, 0]}
                ]
            }
        ],
        "scenes": [
            {
                "id": "wide",
                "duration": 2.0,
                "layers": [{
                    "id": "stageInst",
                    "kind": "component",
                    "component": "stage",
                    "center": [160, 100],
                    "overrides": {
                        "lead": {
                            "lighting": "klaus-warm",
                            "overrides": {
                                "head": {"rotation": -18.0, "keys": [{"at": 1.5, "rotation": 12.0, "ease": "overshoot"}]},
                                "prop": {"asset": "lanternB", "lighting": "glow-cool"}
                            }
                        }
                    }
                }]
            },
            {
                "id": "headless_silhouette",
                "duration": 1.5,
                "layers": [{
                    "id": "actor2",
                    "kind": "component",
                    "component": "actor",
                    "center": [160, 100],
                    "overrides": {
                        "head": {"hidden": true}
                    }
                }]
            }
        ]
    });

    let proj = story::compile(&story_val.to_string(), |_| panic!("unexpected")).unwrap();
    let s1 = &proj.movie.scenes[0];
    let lead = s1.nodes.iter().find(|n| n.id == "stageInst__lead").unwrap();
    assert!(lead.composite && lead.fx.is_some());
    let head = s1
        .nodes
        .iter()
        .find(|n| n.id == "stageInst__lead__head")
        .unwrap();
    assert!((head.tracks["rotation"].initial - (-18.0)).abs() < 1e-6);
    assert_eq!(head.tracks["rotation"].keys.len(), 1);
    let prop = s1
        .nodes
        .iter()
        .find(|n| n.id == "stageInst__lead__prop")
        .unwrap();
    assert!(matches!(&prop.shape, aiv_ir::Shape::Image { asset, .. } if asset == "lanternB"));
    assert!(prop.fx.is_some());

    // Scene 2 hid `head`, so BOTH `head` and its child `hat` must be omitted cleanly!
    let s2 = &proj.movie.scenes[1];
    assert!(s2.nodes.iter().all(|n| !n.id.ends_with("__head")));
    assert!(s2.nodes.iter().all(|n| !n.id.ends_with("__hat")));
    assert!(s2.nodes.iter().any(|n| n.id == "actor2__body"));

    // Negative cases
    for bad in [
        // Unknown part target
        json!({
            "title": "BadPart", "size": [320, 180],
            "components": [{"id": "c", "layers": [{"id": "a", "kind": "circle", "radius": 10, "color": "#FFFFFF"}]}],
            "scenes": [{"id": "s1", "duration": 1.0, "layers": [{"id": "x", "kind": "component", "component": "c", "center": [100, 90], "overrides": {"nonexistent": {"rotation": 10}}}]}]
        }),
        // Overrides on non-component
        json!({
            "title": "BadKind", "size": [320, 180],
            "scenes": [{"id": "s1", "duration": 1.0, "layers": [{"id": "x", "kind": "rect", "center": [100, 90], "size": [20, 20], "overrides": {"a": {"rotation": 5}}}]}]
        }),
        // Conflicting lighting + fx in override
        json!({
            "title": "BadFx", "size": [320, 180],
            "components": [{"id": "c", "layers": [{"id": "a", "kind": "circle", "radius": 10, "color": "#FFFFFF"}]}],
            "scenes": [{"id": "s1", "duration": 1.0, "layers": [{"id": "x", "kind": "component", "component": "c", "center": [100, 90], "overrides": {"a": {"lighting": "glow-warm", "fx": {"blur": 2.0}}}}]}]
        }),
        // Nested overrides targeting a non-component layer
        json!({
            "title": "BadNested", "size": [320, 180],
            "components": [{"id": "c", "layers": [{"id": "a", "kind": "circle", "radius": 10, "color": "#FFFFFF"}]}],
            "scenes": [{"id": "s1", "duration": 1.0, "layers": [{"id": "x", "kind": "component", "component": "c", "center": [100, 90], "overrides": {"a": {"overrides": {"b": {"rotation": 5}}}}}]}]
        }),
    ] {
        assert!(
            story::compile(&bad.to_string(), |_| panic!("unexpected")).is_err(),
            "expected error for {bad}"
        );
    }
}

#[test]
fn show_bible_libraries_extract_inspect_and_reuse() {
    let dir = tempdir().unwrap();

    // 1. Compile multi-episode example cinema_harbor_ep2.json (imports cinema_harbor.json).
    let ep2_aiv = dir.path().join("ep2.aiv");
    let build_ep2 = Command::new(env!("CARGO_BIN_EXE_aiv"))
        .args([
            "story",
            "../../examples/cinema_harbor_ep2.json",
            "--out",
            ep2_aiv.to_str().unwrap(),
            "--poster",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(build_ep2.status.success(), "{:?}", build_ep2);
    let ep2_doc = open(&ep2_aiv).unwrap();
    assert!(
        lint::lint(&ep2_doc).issues.is_empty(),
        "ep2 lint issues: {:?}",
        lint::lint(&ep2_doc).issues
    );
    // Unused artwork from cinema_harbor.json (e.g. clouds, pineBranch, embers) must NOT bloat ep2.aiv!
    assert!(!ep2_doc.assets.contains_key("pineBranch"));
    assert!(ep2_doc.assets.contains_key("ayaBody"));
    assert!(ep2_doc.assets.contains_key("flameCel"));

    // 2. Extract Show Bible directly from compiled cinema_harbor.aiv and inspect it.
    let bible_path = dir.path().join("harbor_bible.json");
    let extract = Command::new(env!("CARGO_BIN_EXE_aiv"))
        .args([
            "library",
            "extract",
            "../../examples/output/cinema_harbor.aiv",
            "--out",
            bible_path.to_str().unwrap(),
            "--name",
            "Harbor Show Bible",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(extract.status.success(), "{:?}", extract);
    let inspect = Command::new(env!("CARGO_BIN_EXE_aiv"))
        .args(["library", "inspect", bible_path.to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    assert!(inspect.status.success(), "{:?}", inspect);
    let summary: Value = serde_json::from_slice(&inspect.stdout).unwrap();
    assert_eq!(summary["name"], "Harbor Show Bible");
    assert!(summary["counts"]["art"].as_u64().unwrap() >= 10);
    assert_eq!(summary["counts"]["cels"], 1);
    let comps = summary["catalog"]["components"].as_array().unwrap();
    let aya_comp = comps.iter().find(|c| c["id"] == "ayaGroup").unwrap();
    let parts: Vec<&str> = aya_comp["parts"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert!(parts.contains(&"head"), "expected head in {parts:?}");
    assert!(parts.contains(&"arm"), "expected arm in {parts:?}");

    // 3. Author Episode 3 using --library harbor_bible.json + local art override of ayaHead!
    let ep3_json = dir.path().join("ep3.json");
    let ep3_aiv = dir.path().join("ep3.aiv");
    std::fs::write(
        &ep3_json,
        serde_json::to_vec(&json!({
            "title": "Episode 3: Dawn",
            "size": [640, 360],
            "fps": 24,
            "art": [{
                "id": "ayaHead",
                "svg": "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 180 180'><circle cx='90' cy='90' r='58' fill='#FFE7C2'/></svg>"
            }],
            "scenes": [{
                "id": "dawn",
                "duration": 2.0,
                "cinemaStyle": "golden",
                "layers": [{
                    "id": "ayaDawn",
                    "kind": "component",
                    "component": "ayaGroup",
                    "center": [320, 220],
                    "scale": 0.7,
                    "lighting": "golden-rim",
                    "overrides": {
                        "head": {"rotation": -12.0}
                    }
                }]
            }]
        }))
        .unwrap(),
    )
    .unwrap();
    let build_ep3 = Command::new(env!("CARGO_BIN_EXE_aiv"))
        .args([
            "story",
            ep3_json.to_str().unwrap(),
            "--library",
            bible_path.to_str().unwrap(),
            "--out",
            ep3_aiv.to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert!(build_ep3.status.success(), "{:?}", build_ep3);
    let ep3_doc = open(&ep3_aiv).unwrap();
    // Local ayaHead override replaced the library's ayaHead, and unused flameCel wasn't embedded!
    assert!(
        std::str::from_utf8(&ep3_doc.assets["ayaHead"])
            .unwrap()
            .contains("#FFE7C2")
    );
    assert!(!ep3_doc.assets.contains_key("flameCel"));

    // 4. Verify MCP library tools (aiv_extract_library, aiv_inspect_library, aiv_compile_story with libraries).
    let mut child = Command::new(env!("CARGO_BIN_EXE_aiv"))
        .args(["mcp", "--root", dir.path().to_str().unwrap()])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mcp_reqs = [
        json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": "aiv_inspect_library", "arguments": {"file": "harbor_bible.json"}}}),
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {"name": "aiv_extract_library", "arguments": {"file": "ep3.aiv", "out": "ep3_bible.json"}}}),
        json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "aiv_compile_story", "arguments": {
            "out": "mcp_ep4.aiv",
            "libraries": ["harbor_bible.json"],
            "storyboard": {
                "title": "MCP Ep4",
                "size": [320, 180],
                "scenes": [{
                    "id": "s1",
                    "duration": 1.0,
                    "layers": [
                        {"id": "lantern", "kind": "component", "component": "heroLanternGroup", "center": [160, 90], "lighting": "glow-warm"}
                    ]
                }]
            }
        }}}),
    ];
    {
        let stdin = child.stdin.as_mut().unwrap();
        for req in &mcp_reqs {
            writeln!(stdin, "{req}").unwrap();
        }
    }
    let mcp_out = child.wait_with_output().unwrap();
    assert!(mcp_out.status.success(), "{:?}", mcp_out);
    let mcp_resps: Vec<Value> = String::from_utf8(mcp_out.stdout)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(mcp_resps.len(), 3);
    assert!(mcp_resps.iter().all(|r| r["result"]["isError"].is_null()));
    assert!(dir.path().join("ep3_bible.json").exists());
    assert!(dir.path().join("mcp_ep4.aiv").exists());

    // 5. Negative cases: traversal, circular import, typo field, duplicate id, missing library.
    let traversal = json!({
        "title": "BadPath",
        "libraries": ["../escape.json"],
        "scenes": [{"id": "s1", "duration": 1.0, "layers": []}]
    });
    assert!(
        story::compile_with_libraries(
            &traversal.to_string(),
            &[],
            |_| panic!(),
            |_| Ok("{}".into())
        )
        .is_err()
    );

    let circular = json!({
        "title": "Cycle",
        "libraries": ["a.json"],
        "scenes": [{"id": "s1", "duration": 1.0, "layers": []}]
    });
    assert!(
        story::compile_with_libraries(
            &circular.to_string(),
            &[],
            |_| panic!(),
            |name| match name {
                "a.json" => Ok(json!({"libraries": ["b.json"]}).to_string()),
                "b.json" => Ok(json!({"libraries": ["a.json"]}).to_string()),
                _ => anyhow::bail!("missing"),
            }
        )
        .is_err()
    );

    let typo_lib = json!({"componets": []}).to_string();
    assert!(story::library::inspect(&typo_lib).is_err());

    let dup_lib = json!({
        "art": [
            {"id": "dup", "svg": "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 10 10'><rect width='10' height='10' fill='#FFF'/></svg>"},
            {"id": "dup", "svg": "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 10 10'><rect width='10' height='10' fill='#000'/></svg>"}
        ]
    })
    .to_string();
    let simple =
        json!({"title": "DupCheck", "scenes": [{"id": "s1", "duration": 1.0, "layers": []}]})
            .to_string();
    assert!(
        story::compile_with_libraries(
            &simple,
            &[("dup_lib.json", &dup_lib)],
            |_| panic!(),
            |_| anyhow::bail!("none")
        )
        .is_err()
    );
}

#[test]
fn mcp_director_notes_human_agent_roundtrip() {
    let dir = tempdir().unwrap();
    let film_path = dir.path().join("collab.aiv");
    let proj = story::compile(
        &json!({
            "title": "HumanAiCollab",
            "size": [320, 180],
            "fps": 24,
            "scenes": [{
                "id": "s1",
                "duration": 2.0,
                "layers": [
                    {"id": "lantern", "kind": "circle", "center": [160, 90], "radius": 24, "color": "#FFAA44"}
                ]
            }]
        })
        .to_string(),
        |_| panic!("unexpected"),
    )
    .unwrap();
    std::fs::write(&film_path, proj.encode().unwrap()).unwrap();

    // Human pins a Director Note on the lantern at 1.0s via sidecar + hit_test.
    let layout = lint::inspect_frame(&proj, 1.0);
    let (hit_id, bounds) = aiv_compiler::notes::hit_test(&layout, [160.0, 90.0]).unwrap();
    assert_eq!(hit_id, "lantern");
    let sha = aiv_container::hash(proj.source.as_bytes());
    let mut book = aiv_compiler::notes::NotesBook {
        version: 1,
        notes: Vec::new(),
        locks: Vec::new(),
    };
    book.add(aiv_compiler::notes::DirectorNote {
        id: String::new(),
        status: aiv_compiler::notes::NoteStatus::Open,
        scene_id: "s1".into(),
        time_sec: 1.0,
        end_sec: Some(1.5),
        point: Some([160.0, 90.0]),
        region: None,
        object_id: Some(hit_id),
        object_bounds: Some(bounds),
        text: "Make the lantern brighter gold".into(),
        author: "human".into(),
        base_source_sha256: sha.clone(),
        resolution: None,
    })
    .unwrap();
    let notes_path = aiv_compiler::notes::sidecar_path(&film_path);
    aiv_compiler::notes::save(&notes_path, &book).unwrap();

    // MCP agent reads open notes, applies a semantic patch, resolves the note, and hits a negative unknown ID.
    let mut child = Command::new(env!("CARGO_BIN_EXE_aiv"))
        .args(["mcp", "--root", dir.path().to_str().unwrap()])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let reqs = [
        json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": "aiv_get_director_notes", "arguments": {"file": "collab.aiv"}}}),
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {"name": "aiv_patch", "arguments": {
            "file": "collab.aiv",
            "out": "collab.aiv",
            "base_sha256": sha,
            "ops": [{"op": "set_object", "scene": "s1", "object": "lantern", "property": "Color", "value": "#FFE88A"}]
        }}}),
        json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "aiv_resolve_note", "arguments": {
            "file": "collab.aiv",
            "note_id": "note-1",
            "resolution": "Updated lantern Color to #FFE88A"
        }}}),
        json!({"jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": {"name": "aiv_get_director_notes", "arguments": {"file": "collab.aiv", "status": "open"}}}),
        json!({"jsonrpc": "2.0", "id": 5, "method": "tools/call", "params": {"name": "aiv_resolve_note", "arguments": {"file": "collab.aiv", "note_id": "note-missing"}}}),
    ];
    {
        let stdin = child.stdin.as_mut().unwrap();
        for req in &reqs {
            writeln!(stdin, "{req}").unwrap();
        }
    }
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{:?}", out);
    let resps: Vec<Value> = String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(resps.len(), 5);

    let r1: Value =
        serde_json::from_str(resps[0]["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(r1["open"], 1);
    assert_eq!(r1["notes"][0]["object_id"], "lantern");
    assert_eq!(r1["current_source_sha256"], sha);

    assert!(resps[1]["result"]["isError"].is_null());
    assert!(resps[2]["result"]["isError"].is_null());

    let r4: Value =
        serde_json::from_str(resps[3]["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(r4["open"], 0);
    assert_eq!(r4["resolved"], 1);

    // Negative: resolving nonexistent note ID fails cleanly with isError: true
    assert_eq!(resps[4]["result"]["isError"], true);
}

#[test]
fn mcp_human_layer_locks_block_ai_patch_until_unlocked() {
    let dir = tempfile::tempdir().unwrap();
    let film_path = dir.path().join("locked.aiv");
    let proj = story::compile(
        &json!({
            "title": "Lock Test",
            "size": [320, 180],
            "fps": 24,
            "scenes": [{
                "id": "s1",
                "duration": 2.0,
                "background": "#101824",
                "layers": [
                    {"id": "lantern", "kind": "circle", "center": [120, 90], "radius": 24, "color": "#FFAA44"},
                    {"id": "moon", "kind": "circle", "center": [240, 60], "radius": 18, "color": "#DCE8FF"}
                ]
            }]
        })
        .to_string(),
        |_| panic!("unexpected"),
    )
    .unwrap();
    std::fs::write(&film_path, proj.encode().unwrap()).unwrap();
    let sha = aiv_container::hash(proj.source.as_bytes());

    let notes_path = aiv_compiler::notes::sidecar_path(&film_path);
    let mut book = aiv_compiler::notes::NotesBook {
        version: 1,
        notes: Vec::new(),
        locks: Vec::new(),
    };
    assert!(book.toggle_lock("s1", Some("lantern".into())).unwrap());
    aiv_compiler::notes::save(&notes_path, &book).unwrap();

    // 1. MCP reports lock, rejects patch on locked layer, allows patch on unlocked layer.
    let mut child = Command::new(env!("CARGO_BIN_EXE_aiv"))
        .args(["mcp", "--root", dir.path().to_str().unwrap()])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let reqs = [
        json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": "aiv_get_director_notes", "arguments": {"file": "locked.aiv"}}}),
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {"name": "aiv_patch", "arguments": {
            "file": "locked.aiv",
            "out": "locked.aiv",
            "base_sha256": sha,
            "ops": [{"op": "set_object", "scene": "s1", "object": "lantern", "property": "Color", "value": "#00FF00"}]
        }}}),
        json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "aiv_patch", "arguments": {
            "file": "locked.aiv",
            "out": "locked.aiv",
            "base_sha256": sha,
            "ops": [{"op": "set_object", "scene": "s1", "object": "moon", "property": "Color", "value": "#FFFFFF"}]
        }}}),
    ];
    {
        let stdin = child.stdin.as_mut().unwrap();
        for req in &reqs {
            writeln!(stdin, "{req}").unwrap();
        }
    }
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{:?}", out);
    let resps: Vec<Value> = String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let r1: Value =
        serde_json::from_str(resps[0]["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(r1["locks"][0]["scene_id"], "s1");
    assert_eq!(r1["locks"][0]["object_id"], "lantern");

    // Negative: locked layer patch is blocked.
    assert_eq!(resps[1]["result"]["isError"], true);
    assert!(
        resps[1]["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("locked by human director")
    );
    // Positive: unlocked layer patch succeeds.
    assert!(resps[2]["result"]["isError"].is_null());

    // 2. Human unlocks the layer; AI patch on lantern now succeeds.
    assert!(!book.toggle_lock("s1", Some("lantern".into())).unwrap());
    aiv_compiler::notes::save(&notes_path, &book).unwrap();
    let updated_sha =
        aiv_container::hash(aiv_compiler::open(&film_path).unwrap().source.as_bytes());
    let mut child2 = Command::new(env!("CARGO_BIN_EXE_aiv"))
        .args(["mcp", "--root", dir.path().to_str().unwrap()])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let stdin = child2.stdin.as_mut().unwrap();
        writeln!(
            stdin,
            "{}",
            json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": "aiv_patch", "arguments": {
                "file": "locked.aiv",
                "out": "locked.aiv",
                "base_sha256": updated_sha,
                "ops": [{"op": "set_object", "scene": "s1", "object": "lantern", "property": "Color", "value": "#FFF2AA"}]
            }}})
        )
        .unwrap();
    }
    let out2 = child2.wait_with_output().unwrap();
    assert!(out2.status.success());
    let resp2: Value =
        serde_json::from_str(String::from_utf8(out2.stdout).unwrap().trim()).unwrap();
    assert!(resp2["result"]["isError"].is_null());
}
