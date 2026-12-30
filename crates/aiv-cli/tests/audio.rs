use aiv_audio::{parse, write_wav};
use std::{fs, process::Command};
use tempfile::tempdir;
const CLICK: &[u8] = include_bytes!("../../../examples/sync/assets/click.wav");
const SRC: &str = include_str!("../../../examples/sync/video.txt");
fn fixture(channels: u16) -> Vec<u8> {
    let mut b = CLICK.to_vec();
    b[22..24].copy_from_slice(&channels.to_le_bytes());
    b[28..32].copy_from_slice(&(96000 * u32::from(channels)).to_le_bytes());
    b[32..34].copy_from_slice(&(channels * 2).to_le_bytes());
    for (i, s) in b[44..].chunks_exact_mut(2).enumerate() {
        let val = if i % channels as usize == 0 {
            20000i16
        } else {
            -20000
        };
        s.copy_from_slice(&val.to_le_bytes());
    }
    b
}
fn sample(wav: &[u8], i: usize) -> [i16; 2] {
    [44 + i * 4, 46 + i * 4].map(|p| i16::from_le_bytes([wav[p], wav[p + 1]]))
}
#[test]
fn riff_validation() {
    assert_eq!(parse(CLICK).unwrap().frames(), 2400);
    for n in 0..CLICK.len() {
        assert!(parse(&CLICK[..n]).is_err());
    }
    for i in [0, 4, 8, 12, 16, 20, 22, 24, 28, 32, 34, 36, 40] {
        let mut b = CLICK.to_vec();
        b[i] ^= 0xff;
        assert!(parse(&b).is_err(), "{i}");
    }
    let mut b = CLICK.to_vec();
    b.splice(36..36, *b"JUNK\x01\0\0\0a\0");
    let len = b.len() as u32 - 8;
    b[4..8].copy_from_slice(&len.to_le_bytes());
    assert_eq!(parse(&b).unwrap().frames(), 2400);
}
#[test]
fn stereo_fades_overlap_saturation_and_scene_offset() {
    let src = "AIV 1.0\nTitle: \"Test\"\nFPS: 30\nSize: 16x16\nDuration: 2s\nScene s from 1s to 2s\nClip a from 1ms to 5ms gain 0.5 fade 1ms 1ms\nClip a from 3ms to 4ms gain 2\nEnd";
    let movie = aiv_language::parse(src).unwrap();
    let mut dst = vec![];
    write_wav(&movie, &[("a".into(), fixture(2))].into(), &mut dst).unwrap();
    assert_eq!(parse(&dst).unwrap().frames(), 96000);
    for (i, v) in [
        (48047, 0),
        (48048, 0),
        (48072, 5000),
        (48096, 10000),
        (48215, 5000),
        (48239, 0),
        (48240, 0),
    ] {
        assert_eq!(sample(&dst, i), [v, -v]);
    }
    assert_eq!(sample(&dst, 48144), [32767, -32768]);
}
#[test]
fn bad_clips_fail() {
    for v in ["-1", "5", "NaN", "1 gain 2"] {
        assert!(aiv_language::parse(&SRC.replace("0.7", v)).is_err());
    }
    for v in ["1500ms", "1400ms", "1499ms", "3001ms", "1501ms"] {
        assert!(aiv_language::parse(&SRC.replace("1550ms", v)).is_err());
    }
    let movie = aiv_language::parse(&SRC.replace("1550ms", "1600ms")).unwrap();
    assert!(
        write_wav(
            &movie,
            &[("click".into(), CLICK.to_vec())].into(),
            Vec::new()
        )
        .is_err()
    );
}
#[test]
fn standalone_cli() {
    let tmp = tempdir().unwrap();
    let path = tmp.path();
    let invoke = |args: &[&str]| {
        let result = Command::new(env!("CARGO_BIN_EXE_aiv"))
            .current_dir(path)
            .args(args)
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&result.stderr)
        );
        result.stdout
    };
    fs::write(path.join("click.wav"), CLICK).unwrap();
    fs::create_dir(path.join("project")).unwrap();
    fs::write(path.join("project/video.txt"), SRC).unwrap();
    invoke(&[
        "import",
        "click.wav",
        "--as",
        "click",
        "--project",
        "project",
    ]);
    invoke(&["compile", "project", "--out", "sync.aiv"]);
    fs::remove_dir_all(path.join("project")).unwrap();
    fs::remove_file(path.join("click.wav")).unwrap();
    invoke(&["validate", "sync.aiv", "--strict"]);
    let manifest: serde_json::Value =
        serde_json::from_slice(&invoke(&["inspect", "sync.aiv", "--manifest"])).unwrap();
    assert_eq!(manifest["required_features"][1], "pcm_audio");
    assert_eq!(manifest["assets"]["click"]["duration_ticks"], "2400");
    invoke(&[
        "extract", "sync.aiv", "--asset", "click", "--out", "copy.wav",
    ]);
    assert_eq!(fs::read(path.join("copy.wav")).unwrap(), CLICK);
    invoke(&["render", "sync.aiv", "--out", "mix.wav"]);
    let wav = fs::read(path.join("mix.wav")).unwrap();
    assert_eq!(parse(&wav).unwrap().frames(), 144000);
    assert!(wav[44..44 + 72000 * 4].iter().all(|&x| x == 0));
    let [a, b] = sample(&wav, 72000);
    assert_eq!(a, b);
    assert_ne!(a, 0);
    assert!(wav[44 + 74400 * 4..].iter().all(|&x| x == 0));
}
#[test]
fn opens_original_alpha() {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/output/sunrise.aiv");
    let p = aiv_compiler::open(&path).unwrap();
    assert!(!aiv_audio::has_audio(&p.movie));
}

#[test]
fn ten_minute_clock() {
    #[derive(Default)]
    struct Sink {
        count: usize,
        first: Option<usize>,
    }
    impl std::io::Write for Sink {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            if self.count >= 44 && self.first.is_none() {
                self.first = b
                    .iter()
                    .position(|v| *v != 0)
                    .map(|i| (self.count + i - 44) / 4);
            }
            self.count += b.len();
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let source = "AIV 1.0\nTitle: \"Long\"\nSize: 16x16\nFPS: 30000/1001\nDuration: 600s\nScene end from 599s to 600s\nClip a from 950ms to 1s\nEnd";
    let movie = aiv_language::parse(source).unwrap();
    let mut sink = Sink::default();
    write_wav(&movie, &[("a".into(), fixture(1))].into(), &mut sink).unwrap();
    assert_eq!(sink.count, 44 + 600 * 48000 * 4);
    assert_eq!(sink.first, Some(600 * 48000 - 2400));
}

#[test]
fn trim_reads_from_offset() {
    let src = SRC.replace("1550ms", "1549ms offset 1ms");
    let m = aiv_language::parse(&src.replace("gain 0.7", "gain 1")).unwrap();
    let mut dst = vec![];
    write_wav(&m, &[("click".into(), CLICK.to_vec())].into(), &mut dst).unwrap();
    assert_eq!(
        sample(&dst, 72000),
        [i16::from_le_bytes([CLICK[140], CLICK[141]]); 2]
    );
}
