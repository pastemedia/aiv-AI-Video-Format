use aiv_compiler::{compile, open};
use aiv_container::{Document, pack, save};
use aiv_language::{parse, ticks};
use aiv_render_cpu::render;
use std::{fs, process::Command};
use tempfile::tempdir;
const SRC: &str = include_str!("../../../examples/sunrise/video.txt");

#[test]
fn timeline() {
    let m = parse(SRC).unwrap();
    assert_eq!(m.frames(), 300);
    for (i, y) in [
        (0, 780.),
        (120, 565.),
        (150, 486.0546875),
        (240, 350.),
        (299, 350.),
    ] {
        assert_eq!(m.scenes[0].nodes[0].position(m.tick(i)), [960., y]);
    }
    let fractional = parse(&SRC.replace("FPS: 30", "FPS: 30000/1001")).unwrap();
    assert_eq!(fractional.tick(5), 8008.0);
    assert_eq!(ticks("0.03125ms").unwrap(), 2);
    assert_eq!(ticks("0.09375ms").unwrap(), 4);
}
#[test]
fn invalid_language() {
    for (a, b) in [
        ("sun circle", "caption circle"),
        ("Move sun", "Move moon"),
        ("960,780", "960,500"),
        ("8s", "11s"),
        ("30", "0"),
        ("140px", "0px"),
        ("AIV 1.0", "AIV 2.0"),
        ("Layer: 1", "Asset: foo"),
        ("Layer: 1", "Color: #FFFFFF"),
        ("10s\nScene", "9s\nScene"),
    ] {
        assert!(parse(&SRC.replace(a, b)).is_err(), "{b}");
    }
    assert!(
        parse(
            &SRC.replace("Beautiful Manipur", "// hi")
                .replace('\n', " // test\r\n")
        )
        .is_ok()
    );
}
#[test]
fn portable_edit_and_seek() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("test.aiv");
    let src = dir.path().join("video.txt");
    fs::write(&src, SRC).unwrap();
    let bytes = compile(dir.path()).unwrap().encode().unwrap();
    save(&path, &bytes, true).unwrap();
    assert!(save(&path, b"broken", false).is_err());
    fs::remove_file(&src).unwrap();
    let p = open(&path).unwrap();
    assert_eq!(p.source, SRC);
    assert_eq!(p.encode().unwrap(), bytes);
    let frame = |tick| render(&p.movie, &p.assets, tick, [192, 108]).unwrap();
    let a = frame(240000.);
    assert_eq!(&a.data()[4 * (48 * 192 + 96)..][..4], &[241, 139, 50, 255]);
    for i in 0..=150 {
        let f = frame(p.movie.tick(i));
        if i == 150 {
            assert_eq!(f.data(), a.data())
        }
    }
    assert!(render(&p.movie, &p.assets, 480000., [192, 108]).is_err());
    fs::write(src, SRC.replace("#F18B32", "#E34935")).unwrap();
    let q = compile(dir.path()).unwrap();
    assert_eq!(p.assets, q.assets);
    let b = render(&q.movie, &q.assets, 240000., [192, 108]).unwrap();
    assert_ne!(a.data(), b.data());
    assert_eq!(a.data()[192 * 4 * 70..], b.data()[192 * 4 * 70..]);
}
#[test]
fn embedded_scripts() {
    let dir = tempdir().unwrap();
    for s in ["Beautiful Manipur", "ꯃꯅꯤꯄꯨꯔ", "মণিপুর", "मणिपुर"]
    {
        fs::write(
            dir.path().join("video.txt"),
            SRC.replace("Beautiful Manipur", s),
        )
        .unwrap();
        let p = compile(dir.path()).unwrap();
        let f = render(&p.movie, &p.assets, 240000., [960, 540]).unwrap();
        assert!(
            f.data()[4 * 960 * 420..]
                .chunks_exact(4)
                .any(|x| x[0] < 100)
        );
    }
}
#[test]
fn aliases_share_one_blob() {
    let dir = tempdir().unwrap();
    let folder = dir.path();
    let assets = folder.join("assets");
    fs::create_dir(&assets).unwrap();
    let m = parse(SRC).unwrap();
    let png = render(&m, &Default::default(), 0., [32, 18]);
    assert!(png.is_err());
    fs::write(folder.join("video.txt"), SRC).unwrap();
    let p = compile(folder).unwrap();
    let bytes = render(&p.movie, &p.assets, 0., [32, 18])
        .unwrap()
        .encode_png()
        .unwrap();
    for n in ["a", "b"] {
        fs::write(assets.join(format!("{n}.png")), &bytes).unwrap();
    }
    let src = SRC.trim_end().strip_suffix("End").unwrap().to_owned()
        + "Object a image\nCenter: 25,20\nAsset: a\nSize: 10,10\nEnd\nObject b image\nCenter: 50,20\nAsset: b\nSize: 10,10\nEnd\nEnd";
    fs::write(folder.join("video.txt"), src).unwrap();
    let path = folder.join("two.aiv");
    save(&path, &compile(folder).unwrap().encode().unwrap(), true).unwrap();
    assert_eq!(
        Document::open(&path)
            .unwrap()
            .entries()
            .iter()
            .filter(|e| e.kind == "ASST")
            .count(),
        2
    );
    let p = open(&path).unwrap();
    assert_eq!(p.assets["a"], p.assets["b"]);
    render(&p.movie, &p.assets, 0., [192, 108]).unwrap();
}
#[test]
fn container_vectors() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("vector.aiv");
    let b = pack(&[
        ("MANF", vec![1; 8]),
        ("SRCE", vec![2; 7]),
        ("IRJS", vec![3; 1]),
        ("TMAP", vec![4; 512]),
    ])
    .unwrap();
    fs::write(&path, &b).unwrap();
    let mut doc = Document::open(&path).unwrap();
    doc.verify().unwrap();
    assert_eq!(doc.entries()[3].codec, 1);
    assert_eq!(doc.entries()[3].offset, "280");
    for i in [
        0,
        8,
        16,
        24,
        32,
        40,
        48,
        56,
        64,
        68,
        70,
        72,
        80,
        88,
        96,
        128,
        207,
        279,
        344,
        b.len() - 65,
        b.len() - 64,
        b.len() - 56,
        b.len() - 1,
    ] {
        let mut bad = b.clone();
        bad[i] ^= 128;
        fs::write(&path, bad).unwrap();
        assert!(
            Document::open(&path).and_then(|mut d| d.verify()).is_err(),
            "offset {i}"
        );
    }
    for i in [0, 63, 64, 127, 128, 280, b.len() - 64, b.len() - 1] {
        fs::write(&path, &b[..i]).unwrap();
        assert!(Document::open(&path).is_err());
    }
}
#[test]
fn cli_roundtrip() {
    let tmp = tempdir().unwrap();
    let call = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_aiv"))
            .current_dir(tmp.path())
            .args(args)
            .output()
            .unwrap()
    };
    for args in [
        vec!["init", "test"],
        vec!["compile", "test", "--out", "demo.aiv"],
        vec!["validate", "demo.aiv", "--strict", "--json"],
        vec!["render", "demo.aiv", "--at", "5s", "--out", "frame.png"],
    ] {
        let o = call(&args);
        assert!(o.status.success(), "{:?}", o);
    }
    assert_eq!(
        call(&["inspect", "demo.aiv", "--source"]).stdout,
        SRC.as_bytes()
    );
    let path = tmp.path().join("demo.aiv");
    let mut b = fs::read(&path).unwrap();
    b[128] ^= 1;
    fs::write(&path, b).unwrap();
    let o = call(&["validate", "demo.aiv", "--strict", "--json"]);
    assert!(!o.status.success());
    assert!(
        String::from_utf8(o.stdout)
            .unwrap()
            .contains("\"valid\":false")
    );
}
#[test]
fn guarded_patch() {
    let dir = tempdir().unwrap();
    let src = SRC
        .replace("Color: #F18B32", "Color: #F18B32 // preserve #F18B32")
        .replace('\n', "\r\n");
    fs::write(dir.path().join("video.txt"), &src).unwrap();
    let patch = || aiv_compiler::ColorPatch {
        version: 1,
        source_sha256: aiv_container::hash(src.as_bytes()),
        scene: "sunrise".into(),
        object: "sun".into(),
        color: "#AA0000".into(),
    };
    let changed = aiv_compiler::edit(compile(dir.path()).unwrap(), patch()).unwrap();
    assert_eq!(changed.source, src.replacen("#F18B32", "#AA0000", 1));
    assert!(aiv_compiler::edit(changed, patch()).is_err());
}
