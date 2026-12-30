use aiv_assets::footage;
use aiv_compiler::{Project, open, story};
use serde_json::{Value, json};
const RIDE: &[u8] = include_bytes!("../../../examples/ride.aivmj");
fn project(clip: Value, layer: Value) -> anyhow::Result<Project> {
    let input = json!({"title":"Play","media":[clip],"scenes":[{"duration":1,"layers":[layer]}]});
    story::compile(&input.to_string(), |id| {
        assert_eq!(id, "ride");
        Ok(RIDE.to_vec())
    })
}
fn frame(bytes: &[u8], i: u64) -> Vec<u8> {
    footage::frame(bytes, i * 1600).unwrap().take()
}
#[test]
fn trim_reverse_speed_loop_and_hold() {
    for repeat in [true, false] {
        let p=project(json!({"id":"clip","video":"ride","trim":[1.,1.4],"speed":2.,"reverse":true,"loop":repeat}),
          json!({"kind":"media","asset":"clip","placement":"background"})).unwrap();
        let video = p.assets.values().next().unwrap();
        assert_eq!(footage::inspect(video).unwrap().1, 48000);
        for i in [0, 1, 5, 6, 13, 29] {
            let expected = 41
                - if repeat {
                    (i * 2) % 12
                } else {
                    (i * 2).min(11)
                };
            assert_eq!(frame(video, i), frame(RIDE, expected));
        }
    }
}
#[test]
fn reused_video_has_one_source_and_one_prepared_asset() {
    let v = json!({"title":"Repeat","size":[720,1280],"media":[{"id":"trip","video":"ride","speed":0.5}],
        "scenes":[{"duration":1,"layers":[{"kind":"media","asset":"trip","placement":"background"}]},
        {"duration":3,"layers":[{"kind":"media","asset":"trip","placement":"bottom-right","start":1}]}]});
    let mut calls = 0;
    let p = story::compile(&v.to_string(), |_| {
        calls += 1;
        Ok(RIDE.to_vec())
    })
    .unwrap();
    assert_eq!(calls, 1);
    assert_eq!(p.assets.len(), 1);
    let data = p.assets.values().next().unwrap();
    assert_eq!(footage::inspect(data).unwrap().1, 96000);
    assert_eq!(frame(data, 59), frame(RIDE, 29));
    let inset = &p.movie.scenes[1].nodes[0];
    assert!(inset.center[0] > 360. && inset.center[1] > 640.);
    assert_eq!(inset.span.as_ref().unwrap().start, 48000);
}
#[test]
fn sequence_keeps_alpha_and_local_time() {
    let mut v: Value =
        serde_json::from_str(include_str!("../../../examples/quick-media.json")).unwrap();
    v["media"][0]["reverse"] = json!(true);
    v["scenes"][0]["layers"][0]["start"] = json!(0.5);
    let build = |v: &Value| story::compile(&v.to_string(), |_| panic!("external asset")).unwrap();
    let p = build(&v);
    let pixel = |t: f64| {
        aiv_render_cpu::render(&p.movie, &p.assets, t * 48000., [320, 180])
            .unwrap()
            .pixel(160, 90)
            .unwrap()
    };
    assert!(pixel(0.).green() < 100);
    assert!(pixel(0.5).green() > 200);
    assert!(pixel(1.).red() > 220);
    assert_eq!(pixel(0.5), pixel(1.5));
    v["media"][0]["trim"] = json!([0, 0.5]);
    assert_eq!(build(&v).assets.len(), 1);
}
#[test]
fn playback_reopens_offline() {
    let mut calls = 0;
    let p = story::compile(include_str!("../../../examples/replay.json"), |id| {
        calls += 1;
        assert_eq!(id, "ride");
        Ok(RIDE.to_vec())
    })
    .unwrap();
    assert_eq!(calls, 1);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("replay.aiv");
    std::fs::write(&path, p.encode().unwrap()).unwrap();
    let q = open(&path).unwrap();
    for t in [5.9, 0., 1.45, 3.2] {
        let view = |p: &Project| {
            aiv_render_cpu::render(&p.movie, &p.assets, t * 48000., [320, 180]).unwrap()
        };
        assert_eq!(view(&p).data(), view(&q).data());
    }
}
#[test]
fn invalid_media_is_rejected() {
    let l = json!({"kind":"media","asset":"m"});
    for def in [
        json!({"id":"m","video":"../outside"}),
        json!({"id":"m","frames":[]}),
        json!({"id":"m","frames":["ride"],"fps":0}),
        json!({"id":"m","video":"ride","trim":[2,1]}),
        json!({"id":"m","video":"ride","trim":[1,5]}),
        json!({"id":"m","video":"ride","speed":0}),
        json!({"id":"m","frames":["ride"],"video":"ride"}),
        json!({"id":"m","video":"ride","fps":30}),
        json!({"id":"m","frames":["ride"]}),
    ] {
        assert!(project(def.clone(), l.clone()).is_err(), "{def}");
    }
    assert!(footage::select(RIDE, &[96]).is_err());
    assert!(footage::select(RIDE, &[0; 901]).is_err());
}
