//! Positive and negative regression tests for codebase audit P0/P1 fixes and movie-grade upgrades.
use aiv_compiler::{compile_source, notes, patch, story};
use aiv_render_cpu::render;
use serde_json::json;
use std::collections::BTreeMap;
use std::process::Command;
use tempfile::tempdir;

fn builtin_latin_ttf() -> Vec<u8> {
    let m = aiv_language::parse(
        "AIV 1.0\nTitle: \"F\"\nSize: 64x64\nFPS: 24\nDuration: 1s\nScene s from 0s to 1s\n  Object t text\n    Text: \"A\"\n    FontSize: 24px\n    Center: 32, 32\n    Color: #FFFFFF\n  End\nEnd\n",
    )
    .unwrap();
    let assets = aiv_assets::resolve(&m, |_| anyhow::bail!("unexpected")).unwrap();
    assets["@Latin"].clone()
}

#[test]
fn custom_embedded_ttf_font_positive_and_negative() {
    let ttf = builtin_latin_ttf();
    assert!(aiv_assets::is_font(&ttf));
    assert!(!aiv_assets::is_font(b"not a font"));

    // Positive: custom embedded font via storyboard fontFamily compiles, embeds as font/ttf (no OFL tag), and renders.
    let story_json = json!({
        "title": "Custom Font Test",
        "size": [256, 128],
        "fps": 24,
        "scenes": [{
            "duration": 1.0,
            "background": "#000000",
            "layers": [{
                "id": "headline",
                "kind": "text",
                "text": "OMEGA",
                "font": 42,
                "fontFamily": "brandFont",
                "center": [128, 64],
                "color": "#FFFFFF"
            }]
        }]
    });
    let proj = story::compile(&story_json.to_string(), |alias| {
        assert_eq!(alias, "brandFont");
        Ok(ttf.clone())
    })
    .unwrap();
    assert!(proj.source.contains("Font: brandFont"));
    let encoded = proj.encode().unwrap();
    let dir = tempdir().unwrap();
    let aiv_path = dir.path().join("custom_font.aiv");
    std::fs::write(&aiv_path, &encoded).unwrap();

    // Reopen strictly & check MANF classification
    let reopened = aiv_compiler::open(&aiv_path).unwrap();
    let mut doc = aiv_container::Document::open(&aiv_path).unwrap();
    let manf: serde_json::Value = serde_json::from_slice(&doc.kind("MANF").unwrap()).unwrap();
    assert_eq!(manf["assets"]["brandFont"]["mime"], "font/ttf");
    assert!(manf["assets"]["brandFont"].get("license").is_none());

    let px = render(&reopened.movie, &reopened.assets, 0.0, [256, 128]).unwrap();
    assert!(
        px.data().chunks_exact(4).any(|p| p[0] > 200),
        "custom embedded font must render visible glyphs"
    );

    // Negative: corrupt bytes for custom font fail cleanly
    let bad = story::compile(&story_json.to_string(), |_| Ok(b"garbage".to_vec()));
    assert!(bad.is_err());
}

#[test]
fn svg_url_substring_allowed_but_external_urls_rejected() {
    // Positive: id="curl_hair" contains substring "url" but is NOT an external URL!
    let good_svg = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><g id="curl_hair"><circle cx="32" cy="32" r="20" fill="#E63946"/></g></svg>"##;
    assert!(aiv_assets::svg(good_svg).is_ok());

    // Negative: external url(...) and protocol schemes remain blocked
    for bad in [
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><rect width="64" height="64" fill="url(https://evil.example/a.svg#g)"/></svg>"#,
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><rect width="64" height="64" fill="url(file:///etc/passwd)"/></svg>"#,
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><rect width="64" height="64" fill="url(data:image/png;base64,AA==)"/></svg>"#,
    ] {
        assert!(aiv_assets::svg(bad.as_bytes()).is_err(), "{bad}");
    }
}

#[test]
fn obj_parse_outward_normals_and_usemtl_materials() {
    // Unit tetrahedron/cube front face (CCW in standard Y-up OBJ)
    let obj = "\
usemtl hull
v -1 -1  1
v  1 -1  1
v  1  1  1
v -1  1  1
f 1 2 3 4
usemtl sail
v -1 -1 -1
v -1  1 -1
v  1  1 -1
v  1 -1 -1
f 5 6 7 8
";
    let mesh = aiv_assets::mesh::parse_obj(obj, aiv_assets::mesh::MeshMaterial::default()).unwrap();
    assert!(
        mesh.materials.len() >= 2,
        "usemtl should produce distinct material slots"
    );
    // Front face (+Z in OBJ, +Z in AIV right-handed camera space) should have outward normal nz > 0.
    let v0 = mesh.vertices[mesh.triangles[0].indices[0] as usize];
    assert!(
        v0.normal[2] > 0.5,
        "front face normal should point outward (+Z), got {:?}",
        v0.normal
    );
}

#[test]
fn non_looping_cel_holds_last_frame_without_wrapping() {
    let f0 = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><rect width="16" height="16" fill="#FF0000"/></svg>"##;
    let f1 = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><rect width="16" height="16" fill="#00FF00"/></svg>"##;
    let f2 = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><rect width="16" height="16" fill="#0000FF"/></svg>"##;
    let cel =
        aiv_assets::cel::encode_frames_mixed(&[f0.as_slice(), f1, f2], [16, 16], [12, 1], false)
            .unwrap();
    let idx_past = aiv_assets::cel::frame_index(&cel, 999_999).unwrap();
    assert_eq!(idx_past, 2, "non-looping cel should hold final frame index");
}

#[test]
fn negative_scale_x_mirroring_zero_collapse_and_3d_parent_rotation() {
    let src = "\
AIV 1.0
Title: \"Transform3D\"
Size: 200x200
FPS: 24
Duration: 1s
Scene s from 0s to 1s
  Background: #000000
  Object p group
    Center: 100, 100
    RotY: 90
  End
  Object c rect
    Parent: p
    Center: 100, 0
    Size: 20, 20
    Color: #FF0000
  End
  Object mirror rect
    Center: 100, 100
    Size: 40, 20
    ScaleX: -1
    Color: #00FF00
  End
  Object collapsed rect
    Center: 100, 100
    Size: 40, 20
    ScaleX: 0
    Color: #0000FF
  End
End
";
    let movie = aiv_language::parse(src).unwrap();
    let poses = movie.scenes[0].poses(0.0).unwrap();
    // Child offset [100, 0, 0] rotated by parent RotY = 90deg -> [0, 0, -100] (x stays ~100, z ~ -100)
    assert!((poses[1].joint[0] - 100.0).abs() < 1e-3);
    assert!(
        poses[1].z.abs() > 99.0,
        "expected 3D Z rotation from parent RotY"
    );
    // Render cleanly without NaN or panic (including ScaleX: -1 and ScaleX: 0)
    let px = render(&movie, &BTreeMap::new(), 0.0, [200, 200]).unwrap();
    assert!(px.data().chunks_exact(4).any(|p| p[1] > 200));
    assert!(
        !px.data().chunks_exact(4).any(|p| p[2] > 200),
        "ScaleX: 0 collapsed rect should not paint blue pixels"
    );

    // Negative: Scale: 0 still rejected (legacy contract)
    let bad = src.replace("ScaleX: 0", "Scale: 0");
    assert!(aiv_language::parse(&bad).is_err());
}

#[test]
fn near_plane_clipping_and_fx_outline_and_image_ellipse_form() {
    // 1. 3D card and 3D mesh crossing near plane must render safely without NaN/panic.
    let cube =
        aiv_assets::mesh::encode(&aiv_assets::mesh::preset("cube", None, None).unwrap()).unwrap();
    let src_3d = "\
AIV 1.0
Title: \"NearPlane3D\"
Size: 256x256
FPS: 24
Duration: 1s
Scene s from 0s to 1s
  Background: #101018
  Camera3D: {\"fov\":50,\"z\":120,\"yaw\":0,\"pitch\":0}
  Object card rect
    Center: 128, 128
    Size: 180, 120
    Z: 100
    RotY: 60
    Color: #44AAFF
  End
  Object box mesh
    Asset: cube
    Center: 128, 128
    Size: 200, 200
    Z: 110
    RotY: 35
  End
End
";
    let mut pool_3d = BTreeMap::new();
    pool_3d.insert("cube".into(), cube);
    let proj_3d = compile_source(src_3d.into(), &pool_3d).unwrap();
    let px_3d = render(&proj_3d.movie, &proj_3d.assets, 0.0, [256, 256]).unwrap();
    assert!(
        px_3d.data().chunks_exact(4).any(|p| p[2] > 80),
        "near-plane clipped 3D scene should render visible non-background geometry"
    );

    // 2. 2D scene verifying Form: ellipse masking on Shape::Image AND ink outline preservation after shade/rim.
    let red_svg = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><rect width="64" height="64" fill="#FF3344"/></svg>"##;
    let src_2d = "\
AIV 1.0
Title: \"FxAndForm\"
Size: 256x256
FPS: 24
Duration: 1s
Scene s from 0s to 1s
  Background: #101018
  Object ovalImg image
    Asset: red
    Center: 64, 64
    Size: 60, 60
    Form: ellipse
  End
  Object inked circle
    Center: 192, 192
    Radius: 28px
    Color: #F5D0A9
    Fx: {\"shade\":{\"angle\":45,\"width\":12,\"softness\":2,\"color\":\"#101530\",\"opacity\":0.8},\"rim\":{\"angle\":-45,\"width\":5,\"softness\":1,\"color\":\"#FFE484\",\"intensity\":1.2},\"outline\":{\"width\":3.0,\"color\":\"#00FF00\",\"opacity\":1.0}}
  End
End
";
    let mut pool_2d = BTreeMap::new();
    pool_2d.insert("red".into(), red_svg.to_vec());
    let proj = compile_source(src_2d.into(), &pool_2d).unwrap();
    let px = render(&proj.movie, &proj.assets, 0.0, [256, 256]).unwrap();
    let data = px.data();

    // Check ink outline green pixel exists around the shaded/rimmed circle (outline runs AFTER shade/rim!)
    let mut green_outline_hits = 0usize;
    for y in 150..235 {
        for x in 150..235 {
            let o = (y * 256 + x) * 4;
            if data[o + 1] > 180 && data[o] < 80 && data[o + 2] < 80 {
                green_outline_hits += 1;
            }
        }
    }
    assert!(
        green_outline_hits > 40,
        "ink outline must remain visible after shade/rim, got {green_outline_hits} green pixels"
    );

    // Check Form: ellipse masked out the corner of ovalImg at (35, 35)
    let corner = (35 * 256 + 35) * 4;
    assert!(
        data[corner] < 40,
        "corner of Form: ellipse image should be masked out (got R={})",
        data[corner]
    );
    let center = (64 * 256 + 64) * 4;
    assert!(
        data[center] > 180,
        "center of Form: ellipse image should be red (got R={})",
        data[center]
    );
}

#[test]
fn audio_reverb_tail_dsp_limiter_and_unicode_tts() {
    // 1. Reverb tail rings out past clip.end into scene silence
    let click = aiv_audio::synth::render_sfx("taiko-hit", Some(0.15), 1.0, 1).unwrap();
    let src = "\
AIV 1.0
Title: \"ReverbTail\"
Size: 64x64
FPS: 24
Duration: 1s
Scene s from 0s to 1s
  Clip hit from 0ms to 150ms gain 1 mix {\"reverb\":0.8,\"lowpass\":6000,\"highpass\":80,\"compress\":0.3}
End
";
    let movie = aiv_language::parse(src).unwrap();
    let mut assets = BTreeMap::new();
    assets.insert("hit".into(), click);
    let mut wav = Vec::new();
    aiv_audio::write_wav(&movie, &assets, &mut wav).unwrap();
    let parsed = aiv_audio::parse(&wav).unwrap();
    // Tail region 160ms..260ms should have non-zero reverb energy!
    let tail_rms = parsed.rms(160 * 48, 260 * 48);
    assert!(
        tail_rms > 1e-4,
        "reverb tail should ring out past clip end (rms={tail_rms})"
    );

    // 2. Unicode/CJK TTS generates deterministic non-empty visemes and handles leading '-' safely
    let cjk = aiv_audio::tts::synthesize("海賊王に俺はなる！", "hero", "builtin", 1.0).unwrap();
    assert!(!cjk.visemes.is_empty(), "CJK text must generate visemes");
    assert!(aiv_audio::parse(&cjk.wav).unwrap().frames() > 4800);

    let dash = aiv_audio::tts::synthesize("-wait, don't go!", "narrator", "builtin", 1.1).unwrap();
    assert!(!dash.visemes.is_empty());
}

#[test]
fn patch_shadow_format_and_parent_hierarchy_locks() {
    let src = "\
AIV 1.0
Title: \"LocksAndPatch\"
Size: 320x180
FPS: 24
Duration: 2s
Scene s from 0s to 2s
  Object rigRoot group
    Center: 160, 90
  End
  Object arm rect
    Parent: rigRoot
    Center: 20, 0
    Size: 40, 20
    Color: #FFFFFF
  End
End
";
    let proj = compile_source(src.into(), &BTreeMap::new()).unwrap();
    let sha = aiv_container::hash(proj.source.as_bytes());

    // 1. Locking rigRoot must block patching child 'arm' via check_patch_locks_in_movie even without '__' naming!
    let mut book = notes::NotesBook {
        version: 1,
        notes: vec![],
        locks: vec![],
    };
    book.toggle_lock("s", Some("rigRoot".into())).unwrap();
    let sp_child = patch::SemanticPatch {
        version: 1,
        base_source_sha256: sha.clone(),
        ops: vec![patch::PatchOp::SetObject {
            scene: "s".into(),
            object: "arm".into(),
            property: "Color".into(),
            value: json!("#FF0000"),
        }],
    };
    assert!(
        book.check_patch_locks_in_movie(&proj.movie, &sp_child)
            .is_err(),
        "locking parent group must protect descendant layers"
    );

    // 2. Patching Shadow with structured JSON emits valid DSL that parses and encodes cleanly
    let sp_shadow = patch::SemanticPatch {
        version: 1,
        base_source_sha256: sha,
        ops: vec![patch::PatchOp::SetObject {
            scene: "s".into(),
            object: "arm".into(),
            property: "Shadow".into(),
            value: json!({"offset": [4, 6], "blur": 8, "color": "#102030", "opacity": 0.5}),
        }],
    };
    let (updated, outcome) = patch::apply(proj, &sp_shadow).unwrap();
    assert_eq!(outcome.ops_applied, 1);
    assert!(updated.source.contains("Shadow: 4,6 8 #102030 0.5"));
    assert!(updated.encode().is_ok());
}

#[test]
fn cli_force_overwrites_and_mcp_rejects_symlink_escape() {
    let dir = tempdir().unwrap();
    let outside = tempdir().unwrap();
    let secret = outside.path().join("secret.aiv");
    std::fs::write(&secret, b"secret").unwrap();

    // Test CLI gen-sfx --force overwrites an existing output WAV cleanly
    let out_wav = dir.path().join("slash.wav");
    std::fs::write(&out_wav, b"stale").unwrap();
    let no_force = Command::new(env!("CARGO_BIN_EXE_aiv"))
        .args([
            "gen",
            "sfx",
            "--preset",
            "sword-slash",
            "--out",
            out_wav.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        !no_force.status.success(),
        "without --force, existing output must not be overwritten"
    );
    let with_force = Command::new(env!("CARGO_BIN_EXE_aiv"))
        .args([
            "gen",
            "sfx",
            "--preset",
            "sword-slash",
            "--out",
            out_wav.to_str().unwrap(),
            "--force",
        ])
        .output()
        .unwrap();
    assert!(
        with_force.status.success(),
        "with --force, gen-sfx must overwrite cleanly: {}",
        String::from_utf8_lossy(&with_force.stderr)
    );
    assert!(std::fs::read(&out_wav).unwrap().starts_with(b"RIFF"));

    // Negative: MCP symlink escape outside root is rejected
    #[cfg(unix)]
    {
        let link = dir.path().join("escape.aiv");
        std::os::unix::fs::symlink(&secret, &link).unwrap();
        let req = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": {
                "name": "aiv_validate",
                "arguments": { "path": "escape.aiv" }
            }
        });
        let mut child = Command::new(env!("CARGO_BIN_EXE_aiv"))
            .args(["mcp", "--root", dir.path().to_str().unwrap()])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        use std::io::Write;
        writeln!(child.stdin.as_mut().unwrap(), "{req}").unwrap();
        drop(child.stdin.take());
        let output = child.wait_with_output().unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            stdout.contains("isError") && stdout.contains("true")
                || stdout.contains("escapes")
                || stdout.contains("error"),
            "MCP must reject symlink escape, got: {stdout}"
        );
    }
}
