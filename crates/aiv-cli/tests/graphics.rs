use aiv_language::parse;
use aiv_render_cpu::render;
use std::process::Command;
const SRC: &str = "AIV 1.0\nTitle: \"Shape\"\nSize: 100x100\nDuration: 2s\nFPS: 30\nScene a from 0s to 2s\nObject bar rect\nCenter: 50,50\nSize: 40,10\nColor: #FFFFFF\nEnd\nRotate bar from 0 to 180 from 0s to 2s ease linear\nScale bar from 1 to 2 from 0s to 2s ease smooth\nOpacity bar from 1 to 0 from 0s to 2s ease linear\nEnd";
#[test]
fn combined_animation() {
    let m = parse(SRC).unwrap();
    let frame = |t| render(&m, &Default::default(), t, [100, 100]).unwrap();
    let a = frame(0.);
    let b = frame(48000.);
    assert_eq!(a.pixel(67, 50).unwrap().red(), 255);
    assert_eq!(b.pixel(67, 50).unwrap().red(), 0);
    assert_eq!(b.pixel(50, 78).unwrap().red(), 188);
    assert_eq!(b.pixel(50, 82).unwrap().red(), 0);
    assert_eq!(frame(48000.).data(), b.data());
}
#[test]
fn static_properties() {
    let src = SRC.split("Rotate").next().unwrap().replace(
        "Size: 40,10",
        "Size: 40,10\nRotation: 90\nOpacity: 0.5\nScale: 1.5",
    ) + "End";
    let m = parse(&src).unwrap();
    assert_eq!(
        render(&m, &Default::default(), 0., [100, 100])
            .unwrap()
            .pixel(50, 78)
            .unwrap()
            .red(),
        188
    );
}
#[test]
fn invalid_properties_and_tracks() {
    for (a, b) in [
        ("to 180", "to NaN"),
        ("to 2 from", "to 0 from"),
        ("to 0 from", "to 1.1 from"),
        ("Opacity bar", "Opacity missing"),
        (
            "Rotate bar",
            "Rotate bar from 0 to 90 from 0s to 1s ease linear\nRotate bar",
        ),
        ("Scale bar from 1", "Scale bar from 2"),
        ("2s ease smooth", "3s ease smooth"),
    ] {
        assert!(parse(&SRC.replace(a, b)).is_err(), "{b}");
    }
}
#[test]
fn reject_external_and_active_svg() {
    for bad in [
        "<script/>",
        "<image href='https://example.org/a'/>",
        "<use href='#a'/>",
        "<path onclick='x'/>",
        "<rect fill='url(file:///a)'/>",
        "<style/>",
        "<foreignObject/>",
        "<text>text</text>",
    ] {
        let xml = format!(
            "<svg xmlns='http://www.w3.org/2000/svg' width='10' height='10'><circle r='2'/>{bad}</svg>"
        );
        assert!(aiv_assets::svg(xml.as_bytes()).is_err(), "{bad}");
    }
}
#[test]
fn vector_round_trip() {
    let tmp = tempfile::tempdir().unwrap();
    let run = |args: &[&str]| {
        let result = Command::new(env!("CARGO_BIN_EXE_aiv"))
            .current_dir(tmp.path())
            .args(args)
            .output()
            .unwrap();
        assert!(result.status.success(), "{:?}", result);
    };
    let p = tmp.path();
    let svg = include_bytes!("../../../examples/orbit/assets/iris.svg");
    std::fs::write(p.join("original.svg"), svg).unwrap();
    std::fs::write(
        p.join("video.txt"),
        include_str!("../../../examples/orbit/video.txt"),
    )
    .unwrap();
    run(&["import", "original.svg", "--as", "iris", "--project", "."]);
    run(&["compile", ".", "--out", "demo.aiv"]);
    std::fs::remove_dir_all(p.join("assets")).unwrap();
    run(&[
        "extract", "demo.aiv", "--asset", "iris", "--out", "copy.svg",
    ]);
    assert_eq!(std::fs::read(p.join("copy.svg")).unwrap(), svg);
    let project = aiv_compiler::open(&p.join("demo.aiv")).unwrap();
    let f = render(&project.movie, &project.assets, 144000., [1280, 720]).unwrap();
    assert_eq!(f.pixel(950, 360).unwrap().red(), 255);
}
