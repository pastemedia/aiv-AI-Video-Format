use aiv_compiler::{open, story};
use aiv_container::Document;
use aiv_render_cpu::render;
use serde_json::{Value, json};
use std::io::Write;
use std::process::{Command, Stdio};
use tempfile::tempdir;

#[test]
fn pirate_anime_all_five_phases_end_to_end() {
    let dir = tempdir().unwrap();
    let aiv_path = dir.path().join("grand_line_episode.aiv");

    // Simple pyramid Wavefront .obj to verify inline OBJ -> .aivmesh compilation.
    let obj_pyramid = "\
v 0.0 1.0 0.0
v -0.8 -0.6 0.8
v 0.8 -0.6 0.8
v 0.8 -0.6 -0.8
v -0.8 -0.6 -0.8
f 1 2 3
f 1 3 4
f 1 4 5
f 1 5 2
f 2 5 4 3
";

    let board = json!({
        "title": "Grand Line Horizon",
        "size": [320, 180],
        "fps": 24,
        // Phase B: Built-in Verlet Cloth & Anime Fluid/FX simulators
        "cloth": [
            {
                "id": "captain_cape",
                "size": [120, 120],
                "fps": 12,
                "duration": 2.0,
                "cols": 8,
                "rows": 7,
                "wind": [38.0, -4.0],
                "gravity": 26.0,
                "gust": 18.0,
                "color": "#C92434",
                "shadeColor": "#7A1222",
                "outlineColor": "#1A0D18",
                "loop": true
            }
        ],
        "fluidFx": [
            {
                "id": "haki_fx",
                "kind": "haki-aura",
                "size": [128, 128],
                "fps": 12,
                "duration": 1.5,
                "color": "#D91C42",
                "coreColor": "#180A1C",
                "intensity": 1.2,
                "loop": true
            },
            {
                "id": "ocean_spray",
                "kind": "water-splash",
                "size": [128, 96],
                "fps": 12,
                "duration": 1.5,
                "color": "#45B8F2",
                "coreColor": "#F2FAFF",
                "loop": true
            },
            {
                "id": "anime_lines",
                "kind": "speed-lines",
                "size": [160, 90],
                "fps": 12,
                "duration": 1.0,
                "color": "#FFFFFF",
                "loop": true
            }
        ],
        // Phase C: Built-in Toon 3D Meshes (presets + Wavefront .obj)
        "meshes": [
            {
                "id": "sunny_ship",
                "preset": "pirate-ship",
                "color": "#9E5C30",
                "accent": "#F4C44E"
            },
            {
                "id": "grand_island",
                "preset": "island",
                "color": "#7D736B",
                "accent": "#4EB857"
            },
            {
                "id": "custom_gem",
                "obj": obj_pyramid,
                "color": "#45D4FF",
                "outlineWidth": 2.0
            }
        ],
        // Phase D: Procedural Anime SFX & BPM-Locked Multi-Track Score
        "sfx": [
            {"id": "slash_hit", "preset": "sword-slash", "pitch": 1.05, "seed": 7},
            {"id": "haki_impact", "preset": "haki-boom", "duration": 1.0, "seed": 11}
        ],
        "music": [
            {
                "id": "grand_theme",
                "mood": "pirate-adventure",
                "bpm": 136,
                "duration": 3.0,
                "seed": 3
            }
        ],
        // Phase E: Offline TTS + Automatic Anime Mouth Lip-Sync Visemes
        "tts": [
            {
                "id": "captain_shout",
                "text": "Set sail for the Grand Line! We are going to find the treasure!",
                "voice": "hero",
                "rate": 1.15,
                "engine": "builtin"
            }
        ],
        "scenes": [{
            "id": "voyage",
            "duration": 3.0,
            "background": "#12305A",
            "cinemaStyle": "anime",
            // Phase A: Native 3D Camera with yaw orbit + DoF
            "camera3d": {
                "fov": 48,
                "pos": [160, 90, 460],
                "rot": [4, -10, 0],
                "dofFocus": 460,
                "dofStrength": 3.0,
                "keys": [
                    {"at": 3.0, "pos": [160, 90, 390], "rot": [4, 14, 0], "ease": "ease-in-out"}
                ]
            },
            "layers": [
                {
                    "id": "far_island",
                    "kind": "mesh",
                    "asset": "grand_island",
                    "center": [245, 76],
                    "size": [110, 80],
                    "z3d": -220,
                    "rotY": 20,
                    "depth": 2
                },
                {
                    "id": "ship_3d",
                    "kind": "mesh",
                    "asset": "sunny_ship",
                    "center": [150, 108],
                    "size": [150, 125],
                    "z3d": -40,
                    "rotY": -25,
                    "depth": 10,
                    "keys": [
                        {"at": 3.0, "rotY": 28, "ease": "ease-in-out"}
                    ]
                },
                {
                    "id": "gem_3d",
                    "kind": "mesh",
                    "asset": "custom_gem",
                    "center": [62, 66],
                    "size": [48, 48],
                    "z3d": 40,
                    "rotX": 18,
                    "rotY": 30,
                    "depth": 14
                },
                {
                    "id": "cape_sim",
                    "kind": "image",
                    "asset": "captain_cape",
                    "center": [120, 118],
                    "size": [74, 74],
                    "z3d": 25,
                    "rotY": 12,
                    "depth": 20
                },
                {
                    "id": "haki_aura_layer",
                    "kind": "image",
                    "asset": "haki_fx",
                    "center": [160, 105],
                    "size": [96, 96],
                    "z3d": 30,
                    "blend": "screen",
                    "depth": 24
                },
                {
                    "id": "splash_layer",
                    "kind": "image",
                    "asset": "ocean_spray",
                    "center": [150, 152],
                    "size": [110, 60],
                    "z3d": 55,
                    "depth": 28
                },
                {
                    "id": "speed_overlay",
                    "kind": "image",
                    "asset": "anime_lines",
                    "center": [160, 90],
                    "size": [320, 180],
                    "opacity": 0.45,
                    "depth": 32
                },
                {
                    "id": "hero_mouth",
                    "kind": "circle",
                    "center": [160, 96],
                    "radius": 6,
                    "color": "#5A1224",
                    "depth": 36,
                    "lipSync": {"tts": "captain_shout", "at": 0.2}
                }
            ],
            "audio": [
                {"asset": "grand_theme", "at": 0.0, "duration": 3.0, "gain": 0.45, "duck": 0.35},
                {"asset": "captain_shout", "at": 0.2, "gain": 1.0, "voice": true},
                {"asset": "slash_hit", "at": 0.8, "gain": 0.8},
                {"asset": "haki_impact", "at": 1.6, "gain": 0.75},
                {"sound": "taiko-hit", "at": 0.0, "duration": 0.8, "gain": 0.65}
            ]
        }]
    });

    // Compile storyboard -> .aiv bytes twice to verify 100% determinism!
    let p1 = story::compile(&board.to_string(), |_| panic!("unexpected external asset")).unwrap();
    let p2 = story::compile(&board.to_string(), |_| panic!("unexpected external asset")).unwrap();
    let bytes1 = p1.encode().unwrap();
    let bytes2 = p2.encode().unwrap();
    assert_eq!(
        bytes1, bytes2,
        "All 5 phases must compile 100% deterministically"
    );

    // Save to disk and verify wire features gate cleanly on camera3d + mesh3d.
    std::fs::write(&aiv_path, &bytes1).unwrap();
    let mut doc = Document::open(&aiv_path).unwrap();
    let manf: Value = serde_json::from_slice(&doc.kind("MANF").unwrap()).unwrap();
    let req_feats: Vec<String> = manf["required_features"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|v| v.as_str().map(str::to_owned))
        .collect();
    assert!(
        req_feats.contains(&"camera3d".to_owned()),
        "manifest must require camera3d: {:?}",
        req_feats
    );
    assert!(
        req_feats.contains(&"mesh3d".to_owned()),
        "manifest must require mesh3d: {:?}",
        req_feats
    );

    // Run `aiv validate --strict`.
    let val = Command::new(env!("CARGO_BIN_EXE_aiv"))
        .args(["validate", "--strict", "--json"])
        .arg(&aiv_path)
        .output()
        .unwrap();
    assert!(
        val.status.success(),
        "strict validate failed: stdout={} stderr={}",
        String::from_utf8_lossy(&val.stdout),
        String::from_utf8_lossy(&val.stderr)
    );

    // Re-open, render early/mid/late frames, verify non-empty and animation motion across time.
    let reopened = open(&aiv_path).unwrap();
    assert!(reopened.movie.scenes[0].camera3d.is_some());
    let f0 = render(&reopened.movie, &reopened.assets, 0.2 * 48000.0, [320, 180]).unwrap();
    let f1 = render(&reopened.movie, &reopened.assets, 1.4 * 48000.0, [320, 180]).unwrap();
    let f2 = render(&reopened.movie, &reopened.assets, 2.6 * 48000.0, [320, 180]).unwrap();
    assert_ne!(
        f0.data(),
        f1.data(),
        "3D camera / mesh / cloth / FX must animate between t=0.2s and t=1.4s"
    );
    assert_ne!(
        f1.data(),
        f2.data(),
        "3D camera / mesh / cloth / FX must animate between t=1.4s and t=2.6s"
    );

    // Verify full stereo audio mix (BGM + TTS + SFX + inline anime SFX) is non-silent!
    let mut wav_out = Vec::new();
    aiv_audio::write_wav(&reopened.movie, &reopened.assets, &mut wav_out).unwrap();
    let parsed_wav = aiv_audio::parse(&wav_out).unwrap();
    assert_eq!(parsed_wav.frames(), 3 * 48_000);
    let max_amp = wav_out[44..]
        .chunks_exact(2)
        .map(|c| i16::from_le_bytes([c[0], c[1]]).unsigned_abs())
        .max()
        .unwrap_or(0);
    assert!(
        max_amp > 2000,
        "mixed anime audio track must be audible, max_amp={max_amp}"
    );
}

#[test]
fn negative_validation_all_five_phases() {
    // 1. Invalid Camera3D FOV & unknown Cam3D track property
    for bad_src in [
        "AIV 1.0\nTitle: \"BadCam\"\nSize: 320x180\nFPS: 24\nDuration: 2s\nScene s from 0s to 2s\n  Camera3D: {\"fov\": 5}\nEnd\n",
        "AIV 1.0\nTitle: \"BadCam\"\nSize: 320x180\nFPS: 24\nDuration: 2s\nScene s from 0s to 2s\n  Camera3D: {\"fov\": 170}\nEnd\n",
        "AIV 1.0\nTitle: \"BadCam\"\nSize: 320x180\nFPS: 24\nDuration: 2s\nScene s from 0s to 2s\n  Cam3D zoom from 1 to 2 from 0s to 1s ease linear\nEnd\n",
    ] {
        assert!(
            aiv_compiler::compile_source(bad_src.to_owned(), &aiv_assets::Assets::new()).is_err(),
            "expected rejection for invalid camera3d source: {bad_src}"
        );
    }

    // 2. Corrupted / truncated .aivmesh and out-of-bounds triangle index + bad OBJ
    assert!(aiv_assets::mesh::decode(b"AIVMESH1short").is_err());
    let mut bad_mesh = aiv_assets::mesh::preset("cube", None, None).unwrap();
    bad_mesh.triangles[0].indices[0] = 99_999;
    assert!(aiv_assets::mesh::encode(&bad_mesh).is_err());
    assert!(
        aiv_assets::mesh::parse_obj(
            "v 0 0 0\nf 1 2 3\n",
            aiv_assets::mesh::MeshMaterial::default()
        )
        .is_err()
    );
    assert!(aiv_assets::mesh::preset("unknown-starship", None, None).is_err());

    // 3. Invalid SFX preset, Music mood, TTS empty text / unknown engine
    assert!(aiv_audio::synth::render_sfx("not-a-sound", None, 1.0, 1).is_err());
    assert!(aiv_audio::synth::render_music("disco-tech", 120.0, 2.0, 1).is_err());
    assert!(aiv_audio::tts::synthesize("   ", "hero", "builtin", 1.0).is_err());
    assert!(aiv_audio::tts::synthesize("Hello", "hero", "cloud-api", 1.0).is_err());

    // 4. Invalid storyboard declarations (bad fluidFx kind, missing lipSync tts id, bad cloth dims)
    for bad_board in [
        json!({
            "title": "BadFx",
            "fluidFx": [{"id": "fx", "kind": "plasma-tornado"}],
            "scenes": [{"duration": 1, "layers": [{"kind": "image", "asset": "fx"}]}]
        }),
        json!({
            "title": "BadLipSync",
            "scenes": [{"duration": 1, "layers": [{"id": "m", "kind": "circle", "radius": 5, "lipSync": {"tts": "missing_tts"}}]}]
        }),
        json!({
            "title": "BadCloth",
            "cloth": [{"id": "c", "cols": 1, "rows": 1}],
            "scenes": [{"duration": 1, "layers": [{"kind": "image", "asset": "c"}]}]
        }),
    ] {
        assert!(
            story::compile(&bad_board.to_string(), |_| panic!("unexpected")).is_err(),
            "expected storyboard rejection for {bad_board}"
        );
    }

    // 5. Backward compatibility: pure 2D movie must NOT emit camera3d or mesh3d required_features.
    let dir = tempdir().unwrap();
    let p2d_path = dir.path().join("pure2d.aiv");
    let pure_2d = story::compile(
        &json!({
            "title": "Pure2D",
            "size": [320, 180],
            "scenes": [{"duration": 1.0, "layers": [{"kind": "circle", "center": [160, 90], "radius": 20, "color": "#FFCC00"}]}]
        })
        .to_string(),
        |_| panic!("unexpected"),
    )
    .unwrap();
    std::fs::write(&p2d_path, pure_2d.encode().unwrap()).unwrap();
    let mut doc_2d = Document::open(&p2d_path).unwrap();
    let manf_2d: Value = serde_json::from_slice(&doc_2d.kind("MANF").unwrap()).unwrap();
    let req_2d: Vec<String> = manf_2d["required_features"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|v| v.as_str().map(str::to_owned))
        .collect();
    assert!(!req_2d.contains(&"camera3d".to_owned()));
    assert!(!req_2d.contains(&"mesh3d".to_owned()));
}

#[test]
fn cli_gen_and_mcp_gen_tools_roundtrip() {
    let dir = tempdir().unwrap();
    let sfx_path = dir.path().join("slash.wav");
    let music_path = dir.path().join("battle.wav");
    let tts_path = dir.path().join("line.wav");
    let mesh_path = dir.path().join("ship.aivmesh");
    let obj_path = dir.path().join("tri.obj");
    let obj_mesh_path = dir.path().join("tri.aivmesh");

    std::fs::write(&obj_path, "v 0 1 0\nv -1 -1 0\nv 1 -1 0\nf 1 2 3\n").unwrap();

    // 1. CLI `aiv gen sfx|music|tts|mesh`
    let out_sfx = Command::new(env!("CARGO_BIN_EXE_aiv"))
        .args(["gen", "sfx", "--preset", "sword-slash", "--json", "--out"])
        .arg(&sfx_path)
        .output()
        .unwrap();
    assert!(out_sfx.status.success(), "{:?}", out_sfx);
    let sfx_json: Value = serde_json::from_slice(&out_sfx.stdout).unwrap();
    assert_eq!(sfx_json["ok"], true);
    assert!(aiv_audio::parse(&std::fs::read(&sfx_path).unwrap()).is_ok());

    let out_music = Command::new(env!("CARGO_BIN_EXE_aiv"))
        .args([
            "gen",
            "music",
            "--mood",
            "anime-battle",
            "--bpm",
            "150",
            "--duration",
            "2",
            "--json",
            "--out",
        ])
        .arg(&music_path)
        .output()
        .unwrap();
    assert!(out_music.status.success(), "{:?}", out_music);
    assert!(aiv_audio::parse(&std::fs::read(&music_path).unwrap()).is_ok());

    let out_tts = Command::new(env!("CARGO_BIN_EXE_aiv"))
        .args([
            "gen",
            "tts",
            "--text",
            "Gear Five!",
            "--voice",
            "hero",
            "--engine",
            "builtin",
            "--json",
            "--out",
        ])
        .arg(&tts_path)
        .output()
        .unwrap();
    assert!(out_tts.status.success(), "{:?}", out_tts);
    let tts_json: Value = serde_json::from_slice(&out_tts.stdout).unwrap();
    assert!(!tts_json["visemes"].as_array().unwrap().is_empty());
    assert!(aiv_audio::parse(&std::fs::read(&tts_path).unwrap()).is_ok());

    let out_mesh = Command::new(env!("CARGO_BIN_EXE_aiv"))
        .args(["gen", "mesh", "--preset", "pirate-ship", "--json", "--out"])
        .arg(&mesh_path)
        .output()
        .unwrap();
    assert!(out_mesh.status.success(), "{:?}", out_mesh);
    let mesh_json: Value = serde_json::from_slice(&out_mesh.stdout).unwrap();
    assert!(mesh_json["triangles"].as_u64().unwrap() > 20);
    assert!(aiv_assets::mesh::decode(&std::fs::read(&mesh_path).unwrap()).is_ok());

    let out_obj = Command::new(env!("CARGO_BIN_EXE_aiv"))
        .args(["gen", "mesh", "--obj"])
        .arg(&obj_path)
        .args(["--color", "#FF8822", "--json", "--out"])
        .arg(&obj_mesh_path)
        .output()
        .unwrap();
    assert!(out_obj.status.success(), "{:?}", out_obj);
    assert!(aiv_assets::mesh::decode(&std::fs::read(&obj_mesh_path).unwrap()).is_ok());

    // Negative CLI check: invalid SFX preset fails cleanly with JSON error.
    let bad_cli = Command::new(env!("CARGO_BIN_EXE_aiv"))
        .args(["gen", "sfx", "--preset", "bad-preset", "--json", "--out"])
        .arg(dir.path().join("bad.wav"))
        .output()
        .unwrap();
    assert!(!bad_cli.status.success());

    // 2. MCP `aiv_gen_sfx`, `aiv_gen_music`, `aiv_gen_tts`, `aiv_gen_mesh`
    let mut child = Command::new(env!("CARGO_BIN_EXE_aiv"))
        .args(["mcp", "--root"])
        .arg(dir.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let stdin = child.stdin.as_mut().unwrap();
        for req in [
            json!({
                "jsonrpc": "2.0", "id": 1, "method": "tools/call",
                "params": {"name": "aiv_gen_sfx", "arguments": {"preset": "haki-boom", "out": "mcp_haki.wav"}}
            }),
            json!({
                "jsonrpc": "2.0", "id": 2, "method": "tools/call",
                "params": {"name": "aiv_gen_music", "arguments": {"mood": "victory", "bpm": 128, "duration": 2.0, "out": "mcp_win.wav"}}
            }),
            json!({
                "jsonrpc": "2.0", "id": 3, "method": "tools/call",
                "params": {"name": "aiv_gen_tts", "arguments": {"text": "Onward!", "voice": "captain", "engine": "builtin", "out": "mcp_tts.wav"}}
            }),
            json!({
                "jsonrpc": "2.0", "id": 4, "method": "tools/call",
                "params": {"name": "aiv_gen_mesh", "arguments": {"preset": "sword", "color": "#DDEEFF", "out": "mcp_sword.aivmesh"}}
            }),
            json!({
                "jsonrpc": "2.0", "id": 5, "method": "tools/call",
                "params": {"name": "aiv_gen_sfx", "arguments": {"preset": "unknown", "out": "mcp_fail.wav"}}
            }),
        ] {
            writeln!(stdin, "{req}").unwrap();
        }
    }
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    let resps: Vec<Value> = String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(resps.len(), 5);
    for (idx, resp) in resps.iter().enumerate().take(4) {
        assert_ne!(
            resp["result"]["isError"], true,
            "MCP call {idx} failed: {resp}"
        );
    }
    assert_eq!(
        resps[4]["result"]["isError"], true,
        "expected error on unknown SFX preset"
    );
    assert!(dir.path().join("mcp_haki.wav").is_file());
    assert!(dir.path().join("mcp_win.wav").is_file());
    assert!(dir.path().join("mcp_tts.wav").is_file());
    assert!(dir.path().join("mcp_sword.aivmesh").is_file());
}
