use aiv_assets::Assets;
use aiv_container::{Document, pack_with_options};
use aiv_language::{parse, parse_with_diagnostics};
use aiv_render_cpu::{Cache, render, render_cached};
use serde_json::{Value, json};
use std::{fs, path::Path, process::Command};
use tempfile::tempdir;

fn aiv_bin() -> &'static str {
    env!("CARGO_BIN_EXE_aiv")
}

fn minimal_png(rgba: [u8; 4]) -> Vec<u8> {
    let mut pix = tiny_skia::Pixmap::new(4, 4).unwrap();
    pix.fill(tiny_skia::Color::from_rgba8(
        rgba[0], rgba[1], rgba[2], rgba[3],
    ));
    pix.encode_png().unwrap()
}

fn minimal_svg(color: &str) -> Vec<u8> {
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><circle cx="8" cy="8" r="6" fill="{color}"/></svg>"##
    )
    .into_bytes()
}

fn sunrise_project_dir() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/sunrise")
}

fn read_example_aiv(name: &str) -> Vec<u8> {
    fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/output")
            .join(name),
    )
    .unwrap()
}

// ---------- 1. RFC §11.2 Binary Container Conformance Vectors ----------

#[test]
fn container_conformance_padding_and_compression_vectors() {
    // Payloads of lengths yielding 0, 1, and 7 padding bytes after alignment,
    // covering both stored (small/incompressible) and zstd-compressed chunks.
    let dir = tempdir().unwrap();
    let p_0 = vec![0x41u8; 8]; // 8-byte aligned (0 pad)
    let p_1 = vec![0x42u8; 7]; // 1 byte pad
    let p_7 = vec![0x43u8; 1]; // 7 bytes pad
    let p_zstd = b"omega-aiv-compressible-payload-".repeat(64);

    let bytes = pack_with_options(
        &[
            ("MANF", p_0.clone()),
            ("SRCE", p_1.clone()),
            ("IRJS", p_7.clone()),
            ("TMAP", p_zstd.clone()),
        ],
        &[("XOPT", b"optional-extension".to_vec())],
        9,
    )
    .unwrap();
    let path = dir.path().join("aligned.aiv");
    fs::write(&path, &bytes).unwrap();

    let mut doc = Document::open(&path).unwrap();
    assert_eq!(doc.entries().len(), 5);
    for entry in doc.entries() {
        assert_eq!(
            entry.offset.parse::<u64>().unwrap() % 8,
            0,
            "chunk {} not 8-byte aligned",
            entry.id
        );
    }
    assert_eq!(doc.read("1").unwrap(), p_0);
    assert_eq!(doc.read("2").unwrap(), p_1);
    assert_eq!(doc.read("3").unwrap(), p_7);
    assert_eq!(doc.read("4").unwrap(), p_zstd);
    assert_eq!(doc.read("5").unwrap(), b"optional-extension");
    assert_eq!(doc.entry("5").unwrap().flags, 0);
}

#[test]
fn container_conformance_negative_vectors() {
    let dir = tempdir().unwrap();
    let valid = read_example_aiv("sunrise.aiv");
    let len = valid.len();

    // 1. Truncated header (< 64 bytes)
    let p = dir.path().join("trunc_hdr.aiv");
    fs::write(&p, &valid[..20]).unwrap();
    assert!(Document::open(&p).is_err());

    // 2. Truncated footer
    let p = dir.path().join("trunc_ftr.aiv");
    fs::write(&p, &valid[..len - 8]).unwrap();
    assert!(Document::open(&p).is_err());

    // 3. Trailing garbage after footer
    let mut extra = valid.clone();
    extra.extend_from_slice(b"EXTRA");
    let p = dir.path().join("trailing.aiv");
    fs::write(&p, &extra).unwrap();
    assert!(Document::open(&p).is_err());

    // 4. Footer index offset disagreement (footer starts at len - 64; index offset at +8)
    let mut bad_footer = valid.clone();
    let ftr_off_pos = len - 56;
    let orig_off = u64::from_le_bytes(bad_footer[ftr_off_pos..ftr_off_pos + 8].try_into().unwrap());
    bad_footer[ftr_off_pos..ftr_off_pos + 8].copy_from_slice(&(orig_off + 8).to_le_bytes());
    let p = dir.path().join("bad_footer.aiv");
    fs::write(&p, &bad_footer).unwrap();
    assert!(Document::open(&p).is_err());

    // 5. Corrupted chunk payload fails SHA-256 verification on read (chunk 1 payload starts at 64 + 64 = 128)
    let mut bad_hash = valid.clone();
    bad_hash[128] ^= 0xFF;
    let p = dir.path().join("bad_hash.aiv");
    fs::write(&p, &bad_hash).unwrap();
    let mut doc = Document::open(&p).unwrap();
    assert!(doc.read("1").is_err());

    // 6. Nonzero reserved flags in chunk 1 header (offset 64 + 4..6 = 2)
    let mut bad_flags = valid.clone();
    bad_flags[68..70].copy_from_slice(&2u16.to_le_bytes());
    let p = dir.path().join("bad_flags.aiv");
    fs::write(&p, &bad_flags).unwrap();
    assert!(Document::open(&p).is_err());

    // 7. Duplicate chunk ID (chunk 2 id set to 1 -> fails index/id check)
    let chunk1_enc = u64::from_le_bytes(valid[72..80].try_into().unwrap()) as usize;
    let chunk2_off = (64 + 64 + chunk1_enc + 7) & !7;
    let mut dup_id = valid.clone();
    dup_id[chunk2_off + 24..chunk2_off + 32].copy_from_slice(&1u64.to_le_bytes());
    let p = dir.path().join("dup_id.aiv");
    fs::write(&p, &dup_id).unwrap();
    assert!(Document::open(&p).is_err());

    // 8. Integer-overflow encoded_length in chunk 1 header
    let mut ovf_file = valid.clone();
    ovf_file[72..80].copy_from_slice(&(u64::MAX - 7).to_le_bytes());
    let p = dir.path().join("ovf.aiv");
    fs::write(&p, &ovf_file).unwrap();
    assert!(Document::open(&p).is_err());

    // 9. Unknown optional chunk accepted; unknown critical chunk rejected
    let proj = aiv_compiler::compile(&sunrise_project_dir()).unwrap();
    let with_opt = proj
        .encode_with_options(3, &[("XEXT", b"hello".to_vec())])
        .unwrap();
    let p_opt = dir.path().join("with_opt.aiv");
    fs::write(&p_opt, &with_opt).unwrap();
    assert!(aiv_compiler::check(&p_opt, false).is_ok());
    assert!(aiv_compiler::check(&p_opt, true).is_err());

    let base = proj.encode().unwrap();
    let p_base = dir.path().join("base.aiv");
    fs::write(&p_base, &base).unwrap();
    let mut base_doc = Document::open(&p_base).unwrap();
    let base_entries: Vec<(String, String)> = base_doc
        .entries()
        .iter()
        .map(|e| (e.id.clone(), e.kind.clone()))
        .collect();
    let mut crit_owned: Vec<(String, Vec<u8>)> = base_entries
        .into_iter()
        .map(|(id, kind)| (kind, base_doc.read(&id).unwrap()))
        .collect();
    crit_owned.push(("XCRT".into(), b"critical-unknown".to_vec()));
    let crit_refs: Vec<(&str, Vec<u8>)> = crit_owned
        .iter()
        .map(|(k, v)| (k.as_str(), v.clone()))
        .collect();
    // Pack rejects unknown critical chunks directly
    assert!(aiv_container::pack(&crit_refs).is_err());

    // Flipping the optional XEXT chunk's flags to 1 (critical) on disk is rejected on open
    let opt_doc = Document::open(&p_opt).unwrap();
    let xext_off = opt_doc
        .entries()
        .iter()
        .find(|e| e.kind == "XEXT")
        .unwrap()
        .offset
        .parse::<usize>()
        .unwrap();
    let mut crit_on_disk = with_opt.clone();
    crit_on_disk[xext_off + 4..xext_off + 6].copy_from_slice(&1u16.to_le_bytes());
    let p_crit = dir.path().join("with_crit.aiv");
    fs::write(&p_crit, &crit_on_disk).unwrap();
    assert!(Document::open(&p_crit).is_err());
}

// ---------- 2. POST/PROV Optional Chunks & `aiv optimize` ----------

#[test]
fn compile_and_optimize_with_poster_and_provenance() {
    let dir = tempdir().unwrap();
    let prov_path = dir.path().join("prov.json");
    let prov_json = json!({
        "creator": "Omega AIV Test",
        "tool": "aiv-cli",
        "signed": false
    });
    fs::write(&prov_path, serde_json::to_vec(&prov_json).unwrap()).unwrap();

    // Default compile (without --poster/--provenance) matches canonical Project::encode()
    let plain_out = dir.path().join("plain.aiv");
    let st = Command::new(aiv_bin())
        .args(["compile"])
        .arg(sunrise_project_dir())
        .args(["--out"])
        .arg(&plain_out)
        .status()
        .unwrap();
    assert!(st.success());
    let expected = aiv_compiler::compile(&sunrise_project_dir())
        .unwrap()
        .encode()
        .unwrap();
    assert_eq!(fs::read(&plain_out).unwrap(), expected);

    // Compile with --poster --provenance --json
    let rich_out = dir.path().join("rich.aiv");
    let out = Command::new(aiv_bin())
        .args(["compile"])
        .arg(sunrise_project_dir())
        .args(["--poster", "--provenance"])
        .arg(&prov_path)
        .args(["--out"])
        .arg(&rich_out)
        .arg("--json")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let summary: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(summary["valid"], true);

    // Validate strictly
    let val = Command::new(aiv_bin())
        .args(["validate"])
        .arg(&rich_out)
        .args(["--strict", "--json"])
        .output()
        .unwrap();
    assert!(val.status.success());
    let val_json: Value = serde_json::from_slice(&val.stdout).unwrap();
    assert_eq!(val_json["valid"], true);

    // Inspect provenance
    let insp = Command::new(aiv_bin())
        .args(["inspect"])
        .arg(&rich_out)
        .arg("--provenance")
        .output()
        .unwrap();
    assert!(insp.status.success());
    let read_prov: Value = serde_json::from_slice(&insp.stdout).unwrap();
    assert_eq!(read_prov, prov_json);

    // Extract poster PNG
    let poster_out = dir.path().join("poster.png");
    let ext = Command::new(aiv_bin())
        .args(["extract"])
        .arg(&rich_out)
        .args(["--poster", "--out"])
        .arg(&poster_out)
        .status()
        .unwrap();
    assert!(ext.success());
    let poster_bytes = fs::read(&poster_out).unwrap();
    let [pw, ph] = aiv_assets::validate_image(&poster_bytes).unwrap();
    assert!(pw <= 640 && ph <= 360, "poster size {pw}x{ph} exceeded cap");

    // Optimize with max preset preserves POST & PROV and stays valid
    let opt_out = dir.path().join("optimized.aiv");
    let opt = Command::new(aiv_bin())
        .args(["optimize"])
        .arg(&rich_out)
        .args(["--preset", "max", "--out"])
        .arg(&opt_out)
        .arg("--json")
        .output()
        .unwrap();
    assert!(
        opt.status.success(),
        "{}",
        String::from_utf8_lossy(&opt.stderr)
    );
    let opt_json: Value = serde_json::from_slice(&opt.stdout).unwrap();
    assert_eq!(opt_json["preset"], "max");
    assert_eq!(opt_json["level"], 19);
    let opt_chunks = opt_json["optional_chunks"].as_array().unwrap();
    assert!(opt_chunks.iter().any(|v| v == "POST"));
    assert!(opt_chunks.iter().any(|v| v == "PROV"));

    assert!(aiv_compiler::check(&opt_out, false).is_ok());

    // Unsupported preset exits with code 4
    let bad_preset = dir.path().join("bad_preset.aiv");
    let bad = Command::new(aiv_bin())
        .args(["optimize"])
        .arg(&rich_out)
        .args(["--preset", "ultra", "--out"])
        .arg(&bad_preset)
        .arg("--json")
        .output()
        .unwrap();
    assert_eq!(bad.status.code(), Some(4));

    // Invalid POST and PROV chunks are rejected by validate_optional and check()
    assert!(aiv_compiler::validate_optional("POST", b"not-a-png").is_err());
    assert!(aiv_compiler::validate_optional("PROV", b"[1,2,3]").is_err());
    assert!(aiv_compiler::validate_optional("PROV", b"{bad json").is_err());

    let mut plain_doc = Document::open(&plain_out).unwrap();
    let plain_entries: Vec<(String, String)> = plain_doc
        .entries()
        .iter()
        .map(|e| (e.id.clone(), e.kind.clone()))
        .collect();
    let crit_owned: Vec<(String, Vec<u8>)> = plain_entries
        .into_iter()
        .map(|(id, kind)| (kind, plain_doc.read(&id).unwrap()))
        .collect();
    let crit_refs: Vec<(&str, Vec<u8>)> = crit_owned
        .iter()
        .map(|(k, v)| (k.as_str(), v.clone()))
        .collect();
    let corrupt_prov = pack_with_options(&crit_refs, &[("PROV", b"[1,2,3]".to_vec())], 3).unwrap();
    let corrupt_path = dir.path().join("corrupt_prov.aiv");
    fs::write(&corrupt_path, &corrupt_prov).unwrap();
    assert!(aiv_compiler::check(&corrupt_path, false).is_err());
}

// ---------- 3. Structured Diagnostics, Spans, Suggestions & Warnings ----------

#[test]
fn structured_diagnostics_spans_suggestions_and_warnings() {
    // Unknown object in Move -> AIV-E021 with exact line/column and did-you-mean suggestion
    let bad_move = "\
AIV 1.0
Title: \"Diag\"
Size: 320x180
FPS: 30
Duration: 2s
Scene main from 0s to 2s
  Background: #000000
  Object sun Circle
    Center: 100,100
    Radius: 20px
    Color: #FFD166
  End
  Move sun1 from 100,100 to 200,100 from 0s to 1s ease linear
End
";
    let diag = parse_with_diagnostics(bad_move).unwrap_err();
    assert_eq!(diag.code, "AIV-E021");
    assert_eq!(diag.severity, "error");
    assert_eq!(diag.line, 13);
    assert_eq!(diag.column, 8);
    assert_eq!(diag.suggestion.as_deref(), Some("did you mean 'sun'?"));

    // Unknown Parent -> AIV-E021 with exact column and suggestion
    let bad_parent = "\
AIV 1.0
Title: \"Diag\"
Size: 320x180
FPS: 30
Duration: 1s
Scene main from 0s to 1s
  Object body Group
    Center: 100,100
  End
  Object head Circle
    Center: 0,-20
    Radius: 10px
    Color: #FFFFFF
    Parent: boddy
  End
End
";
    let diag = parse_with_diagnostics(bad_parent).unwrap_err();
    assert_eq!(diag.code, "AIV-E021");
    assert_eq!(diag.line, 14);
    assert_eq!(diag.column, 13);
    assert_eq!(diag.suggestion.as_deref(), Some("did you mean 'body'?"));

    // Typo in object property -> AIV-E001 with suggestion
    let bad_prop = "\
AIV 1.0
Title: \"Diag\"
Size: 320x180
FPS: 30
Duration: 1s
Scene main from 0s to 1s
  Object dot Circle
    Center: 50,50
    Radius: 10px
    Color: #FFFFFF
    Blnd: screen
  End
End
";
    let diag = parse_with_diagnostics(bad_prop).unwrap_err();
    assert_eq!(diag.code, "AIV-E001");
    assert_eq!(diag.line, 11);
    assert_eq!(diag.column, 5);
    assert_eq!(diag.suggestion.as_deref(), Some("did you mean 'blend'?"));

    // Tick-rounding warning AIV-W001 collected in ParseReport.warnings
    let rounded = "\
AIV 1.0
Title: \"Warn\"
Size: 320x180
FPS: 30
Duration: 1.00001s
Scene main from 0s to 1.00001s
  Background: #000000
End
";
    let report = parse_with_diagnostics(rounded).unwrap();
    assert!(
        report.warnings.len() >= 2
            && report
                .warnings
                .iter()
                .all(|w| w.code == "AIV-W001" && w.severity == "warning")
    );
    assert_eq!(report.warnings[0].line, 5);

    // CLI `aiv compile --json` surfaces structured diagnostic object and exit code 3
    let dir = tempdir().unwrap();
    fs::write(dir.path().join("video.txt"), bad_move).unwrap();
    let out = Command::new(aiv_bin())
        .args(["compile"])
        .arg(dir.path())
        .args(["--out"])
        .arg(dir.path().join("out.aiv"))
        .arg("--json")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(3));
    let payload: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(payload["valid"], false);
    assert_eq!(payload["diagnostic"]["code"], "AIV-E021");
    assert_eq!(payload["diagnostic"]["line"], 13);
    assert_eq!(payload["diagnostic"]["column"], 8);
    assert_eq!(payload["diagnostic"]["suggestion"], "did you mean 'sun'?");
}

// ---------- 4. Cross-Frame Renderer Cache ----------

#[test]
fn renderer_cache_matches_uncached_and_invalidates_on_asset_change() {
    let src = "\
AIV 1.0
Title: \"Cache\"
Size: 160x90
FPS: 30
Duration: 1s
Scene main from 0s to 1s
  Background: #102030
  Object photo Image
    Center: 50,45
    Size: 40,40
    Asset: pic
    Shadow: 2,2 4 #000000 0.4
  End
  Object badge Image
    Center: 110,45
    Size: 40,40
    Asset: vec
  End
  Move photo from 50,45 to 70,45 from 0s to 1s ease linear
  Move badge from 110,45 to 90,45 from 0s to 1s ease smooth
End
";
    let movie = parse(src).unwrap();
    let mut assets = Assets::new();
    assets.insert("pic".into(), minimal_png([240, 60, 40, 255]));
    assets.insert("vec".into(), minimal_svg("#38BDF8"));

    let mut cache = Cache::default();
    assert!(cache.is_empty());

    for frame in [0u64, 5, 15, 29] {
        let tick = movie.tick(frame);
        let uncached = render(&movie, &assets, tick, [160, 90]).unwrap();
        let cached = render_cached(&movie, &assets, tick, [160, 90], &mut cache).unwrap();
        assert_eq!(cached.data(), uncached.data(), "frame {frame} diverged");
    }
    assert_eq!(cache.len(), 2);

    // Mutate asset bytes under the same alias -> cache must miss and render updated color
    let before = render_cached(&movie, &assets, 0., [160, 90], &mut cache).unwrap();
    assets.insert("pic".into(), minimal_png([40, 220, 90, 255]));
    let after = render_cached(&movie, &assets, 0., [160, 90], &mut cache).unwrap();
    let fresh = render(&movie, &assets, 0., [160, 90]).unwrap();
    assert_ne!(before.data(), after.data());
    assert_eq!(after.data(), fresh.data());

    cache.clear();
    assert!(cache.is_empty());
}

// ---------- 5. Deterministic Seeded Mutation Fuzzing ----------

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    fn mutate(&mut self, seed: &[u8]) -> Vec<u8> {
        let mut out = seed.to_vec();
        let ops = (self.next() % 6) + 1;
        for _ in 0..ops {
            match self.next() % 5 {
                0 if !out.is_empty() => {
                    let i = (self.next() as usize) % out.len();
                    out[i] ^= 1 << (self.next() % 8);
                }
                1 if !out.is_empty() => {
                    let i = (self.next() as usize) % out.len();
                    out[i] = self.next() as u8;
                }
                2 if out.len() > 1 => {
                    let new_len = (self.next() as usize) % out.len();
                    out.truncate(new_len);
                }
                3 if out.len() < 4096 => {
                    let pos = (self.next() as usize) % (out.len() + 1);
                    out.insert(pos, self.next() as u8);
                }
                _ if out.len() >= 8 => {
                    let pos = (self.next() as usize) % (out.len() - 7);
                    let extreme = match self.next() % 3 {
                        0 => u64::MAX,
                        1 => 0,
                        _ => 0x7fff_ffff_ffff_ffff,
                    };
                    out[pos..pos + 8].copy_from_slice(&extreme.to_le_bytes());
                }
                _ => {}
            }
        }
        out
    }
}

#[test]
fn seeded_mutation_fuzzing_never_panics() {
    let mut rng = Rng(0x5EED_A170_2026_0001);
    let dir = tempdir().unwrap();

    // 1. Container fuzzing
    let aiv_seed = read_example_aiv("sunrise.aiv");
    let path = dir.path().join("fuzz.aiv");
    for _ in 0..160 {
        let sample = rng.mutate(&aiv_seed);
        fs::write(&path, &sample).unwrap();
        if let Ok(mut doc) = Document::open(&path) {
            let ids: Vec<String> = doc.entries().iter().map(|e| e.id.clone()).collect();
            for id in ids {
                let _ = doc.read(&id);
            }
        }
        let _ = aiv_compiler::check(&path, false);
    }

    // 2. Language fuzzing
    let lang_seed = fs::read(sunrise_project_dir().join("video.txt")).unwrap();
    for _ in 0..240 {
        let sample = rng.mutate(&lang_seed);
        if let Ok(s) = std::str::from_utf8(&sample) {
            let _ = parse_with_diagnostics(s);
        }
    }

    // 3. Assets (SVG / PNG / JPEG / AIVMJ) fuzzing
    let svg_seed = minimal_svg("#FF8800");
    let png_seed = minimal_png([10, 20, 30, 255]);
    let mut aivmj_seed = b"AIVMJ1\0\0".to_vec();
    aivmj_seed.extend_from_slice(&[0u8; 40]);
    for seed in [&svg_seed, &png_seed, &aivmj_seed] {
        for _ in 0..120 {
            let sample = rng.mutate(seed);
            let _ = aiv_assets::validate_image(&sample);
            let _ = aiv_assets::svg(&sample);
            let _ = aiv_assets::still_image(sample.clone());
            if let Ok((_, dur)) = aiv_assets::footage::inspect(&sample) {
                let _ = aiv_assets::footage::frame(&sample, 0);
                if dur > 0 {
                    let _ = aiv_assets::footage::frame(&sample, dur.saturating_sub(1));
                }
            }
        }
    }

    // 4. Audio WAV fuzzing
    let sync_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/output/sync.aiv");
    let sync_proj = aiv_compiler::open(&sync_path).unwrap();
    let mut wav_seed = Vec::new();
    aiv_audio::write_wav(&sync_proj.movie, &sync_proj.assets, &mut wav_seed).unwrap();
    for _ in 0..160 {
        let sample = rng.mutate(&wav_seed);
        let _ = aiv_audio::parse(&sample);
    }

    // 5. Storyboard JSON fuzzing
    let story_seed = aiv_compiler::story::SAMPLE.as_bytes();
    for _ in 0..120 {
        let sample = rng.mutate(story_seed);
        if let Ok(s) = std::str::from_utf8(&sample) {
            let _ = aiv_compiler::story::compile_with_plan(s, |_| anyhow::bail!("no assets"));
        }
    }
}

#[test]
fn edit_preserves_provenance_refreshes_poster_and_optimize_force_works() {
    let dir = tempdir().unwrap();
    let prov_path = dir.path().join("prov.json");
    let prov_json = json!({"author": "test", "version": 1});
    fs::write(&prov_path, serde_json::to_vec(&prov_json).unwrap()).unwrap();

    let rich = dir.path().join("rich.aiv");
    let st = Command::new(aiv_bin())
        .args(["compile"])
        .arg(sunrise_project_dir())
        .args(["--poster", "--provenance"])
        .arg(&prov_path)
        .args(["--out"])
        .arg(&rich)
        .status()
        .unwrap();
    assert!(st.success());

    let poster_before = dir.path().join("before.png");
    assert!(
        Command::new(aiv_bin())
            .args(["extract"])
            .arg(&rich)
            .args(["--poster", "--out"])
            .arg(&poster_before)
            .status()
            .unwrap()
            .success()
    );

    // Edit color via red.json -> PROV preserved verbatim, POST refreshed to new color
    let edited = dir.path().join("edited.aiv");
    assert!(
        Command::new(aiv_bin())
            .args(["edit"])
            .arg(&rich)
            .args(["--patch"])
            .arg(sunrise_project_dir().join("red.json"))
            .args(["--out"])
            .arg(&edited)
            .status()
            .unwrap()
            .success()
    );
    assert!(aiv_compiler::check(&edited, false).is_ok());
    let insp = Command::new(aiv_bin())
        .args(["inspect"])
        .arg(&edited)
        .arg("--provenance")
        .output()
        .unwrap();
    assert!(insp.status.success());
    assert_eq!(
        serde_json::from_slice::<Value>(&insp.stdout).unwrap(),
        prov_json
    );
    let poster_after = dir.path().join("after.png");
    assert!(
        Command::new(aiv_bin())
            .args(["extract"])
            .arg(&edited)
            .args(["--poster", "--out"])
            .arg(&poster_after)
            .status()
            .unwrap()
            .success()
    );
    assert_ne!(
        fs::read(&poster_before).unwrap(),
        fs::read(&poster_after).unwrap()
    );

    // Optimize in-place without --force fails cleanly; with --force succeeds atomically
    let fail = Command::new(aiv_bin())
        .args(["optimize"])
        .arg(&edited)
        .args(["--out"])
        .arg(&edited)
        .output()
        .unwrap();
    assert!(!fail.status.success());
    assert!(
        String::from_utf8_lossy(&fail.stderr).contains("--force"),
        "{}",
        String::from_utf8_lossy(&fail.stderr)
    );

    let ok = Command::new(aiv_bin())
        .args(["optimize"])
        .arg(&edited)
        .args(["--preset", "max", "--out"])
        .arg(&edited)
        .args(["--force", "--json"])
        .output()
        .unwrap();
    assert!(
        ok.status.success(),
        "{}",
        String::from_utf8_lossy(&ok.stderr)
    );
    assert!(aiv_compiler::check(&edited, false).is_ok());

    // Duplicate POST or PROV optional chunks are rejected by pack_with_options
    let base = aiv_compiler::compile(&sunrise_project_dir()).unwrap();
    assert!(
        base.encode_with_options(3, &[("PROV", b"{}".to_vec()), ("PROV", b"{}".to_vec())])
            .is_err()
    );
    let png = minimal_png([1, 2, 3, 255]);
    assert!(
        base.encode_with_options(3, &[("POST", png.clone()), ("POST", png)])
            .is_err()
    );
}

#[test]
fn span_and_multihop_parent_locations_and_json_warnings() {
    // 1. Span exceeding scene reports the exact Span: line and column (line 12, col 11)
    let bad_span = "\
AIV 1.0
Title: \"SpanLoc\"
Size: 320x180
FPS: 30
Duration: 2s
Scene main from 0s to 2s
  Background: #000000
  Object dot Circle
    Center: 50,50
    Radius: 10px
    Color: #FFFFFF
    Span: 0s 5s
  End
End
";
    let diag = parse_with_diagnostics(bad_span).unwrap_err();
    assert_eq!(diag.code, "AIV-E001");
    assert_eq!(diag.line, 12);
    assert_eq!(diag.column, 11);
    assert!(diag.message.contains("span exceeds scene"));

    // 2. Multi-hop missing Parent reports the middle node's Parent: line, not child's
    let bad_chain = "\
AIV 1.0
Title: \"Chain\"
Size: 320x180
FPS: 30
Duration: 1s
Scene main from 0s to 1s
  Object child Circle
    Center: 0,0
    Radius: 5px
    Color: #FFFFFF
    Parent: mid
  End
  Object mid Group
    Center: 50,50
    Parent: root1
  End
  Object root Group
    Center: 10,10
  End
End
";
    let diag = parse_with_diagnostics(bad_chain).unwrap_err();
    assert_eq!(diag.code, "AIV-E021");
    assert_eq!(diag.line, 15);
    assert_eq!(diag.column, 13);
    assert_eq!(diag.suggestion.as_deref(), Some("did you mean 'root'?"));

    // 3. Warnings surfaced in `aiv compile --json` and `aiv validate --json`
    let warn_src = "\
AIV 1.0
Title: \"WarnJson\"
Size: 320x180
FPS: 30
Duration: 1.00001s
Scene main from 0s to 1.00001s
  Background: #000000
End
";
    let dir = tempdir().unwrap();
    fs::write(dir.path().join("video.txt"), warn_src).unwrap();
    let out_aiv = dir.path().join("warn.aiv");
    let comp = Command::new(aiv_bin())
        .args(["compile"])
        .arg(dir.path())
        .args(["--out"])
        .arg(&out_aiv)
        .arg("--json")
        .output()
        .unwrap();
    assert!(comp.status.success());
    let comp_json: Value = serde_json::from_slice(&comp.stdout).unwrap();
    let comp_warns = comp_json["warnings"].as_array().unwrap();
    assert!(!comp_warns.is_empty());
    assert_eq!(comp_warns[0]["code"], "AIV-W001");

    let val = Command::new(aiv_bin())
        .args(["validate"])
        .arg(&out_aiv)
        .args(["--strict", "--json"])
        .output()
        .unwrap();
    assert!(val.status.success());
    let val_json: Value = serde_json::from_slice(&val.stdout).unwrap();
    let val_warns = val_json["warnings"].as_array().unwrap();
    assert!(!val_warns.is_empty());
    assert_eq!(val_warns[0]["code"], "AIV-W001");
}

#[test]
fn renderer_cache_covers_static_text_and_aivmj_video_frames() {
    // Static text (sunrise.aiv)
    let sunrise_path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/output/sunrise.aiv");
    let sunrise = aiv_compiler::open(&sunrise_path).unwrap();
    let mut cache = Cache::default();
    for frame in [0u64, 30, 150] {
        let t = sunrise.movie.tick(frame);
        let a = render(&sunrise.movie, &sunrise.assets, t, [320, 180]).unwrap();
        let b = render_cached(&sunrise.movie, &sunrise.assets, t, [320, 180], &mut cache).unwrap();
        assert_eq!(a.data(), b.data());
    }
    assert!(!cache.is_empty(), "expected shaped text to populate cache");

    // AIVMJ video (timeline.aiv)
    let timeline_path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/output/timeline.aiv");
    let timeline = aiv_compiler::open(&timeline_path).unwrap();
    cache.clear();
    for tick in [48000. * 5., 48000. * 5. + 400., 48000. * 7.] {
        let a = render(&timeline.movie, &timeline.assets, tick, [320, 180]).unwrap();
        let b = render_cached(
            &timeline.movie,
            &timeline.assets,
            tick,
            [320, 180],
            &mut cache,
        )
        .unwrap();
        assert_eq!(a.data(), b.data());
    }
    assert!(!cache.is_empty(), "expected video frames to populate cache");
}
