use aiv_assets::footage;
use aiv_language::parse;
use aiv_render_cpu::render;
use std::path::Path;

const SOURCE: &str = "AIV 1.0
Title: \"Transition\"
Size: 16x16
FPS: 30
Duration: 2s
Scene a from 0s to 1s
Background: #000000
End
Scene b from 1s to 2s
Transition: dissolve 500ms
Background: #FFFFFF
Object dot circle
Center: 8,8
Radius: 6px
Color: #FF0000
Span: 500ms 750ms
End
End";

#[test]
fn transition_pixels_and_exclusive_trim_end() {
    for kind in ["wipe", "dissolve"] {
        let m = parse(&SOURCE.replace("dissolve", kind)).unwrap();
        let green = |ms, x| {
            render(&m, &Default::default(), f64::from(ms) * 48., [16, 16])
                .unwrap()
                .pixel(x, 8)
                .unwrap()
                .green()
        };
        assert_eq!(green(1000, 4), 0);
        if kind == "wipe" {
            assert_eq!((green(1250, 4), green(1250, 12)), (255, 0));
        } else {
            assert!((187..=189).contains(&green(1250, 8)));
        }
        assert_eq!((green(1500, 8), green(1750, 8)), (0, 255));
    }
}
#[test]
fn reject_invalid_edits() {
    for (key, bad) in [
        ("dissolve", "unknown"),
        ("dissolve 500ms", "wipe 2s"),
        ("dissolve 500ms", "wipe 0s"),
        ("to 1s", "to 900ms"),
        ("500ms 750ms", "800ms 750ms"),
        ("500ms 750ms", "500ms 2s"),
    ] {
        assert!(parse(&SOURCE.replace(key, bad)).is_err(), "{bad}");
    }
}
#[test]
fn embedded_video_and_invalid_ranges() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/output/timeline.aiv");
    let p = aiv_compiler::open(&path).unwrap();
    let mut bytes = p.assets["sync"].clone();
    let (size, ticks) = footage::inspect(&bytes).unwrap();
    assert_eq!((size, ticks), ([1280, 720], 144000));
    assert!(footage::frame(&bytes, ticks).is_err());
    let image = render(&p.movie, &p.assets, 7. * 48000., size).unwrap();
    assert_eq!(image.data(), footage::frame(&bytes, 48000).unwrap().data());
    bytes[16..20].fill(0);
    assert!(footage::inspect(&bytes).is_err());
    assert!(footage::encode(vec![vec![0; 32]]).is_err());
}

#[test]
fn strict_validation_decodes_interior_frames() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/output/timeline.aiv");
    let mut p = aiv_compiler::open(&path).unwrap();
    let bytes = p.assets.get_mut("sync").unwrap();
    let start = u32::from_le_bytes(bytes[16..20].try_into().unwrap()) as usize;
    let end = u32::from_le_bytes(bytes[20..24].try_into().unwrap()) as usize;
    // Retain SOF and EOI while breaking the scan structure of the second frame.
    let scan = bytes[start..end]
        .windows(2)
        .position(|w| w == [255, 218])
        .unwrap()
        + start;
    bytes[scan + 2..scan + 4].fill(0);
    footage::inspect(bytes).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("damaged.aiv");
    std::fs::write(&file, p.encode().unwrap()).unwrap();
    let result = std::process::Command::new(env!("CARGO_BIN_EXE_aiv"))
        .arg("validate")
        .arg(file)
        .arg("--strict")
        .output()
        .unwrap();
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("Decode sync at tick 1600"));
}
