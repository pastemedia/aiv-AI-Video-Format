use aiv_compiler::{Project, open, story};
use aiv_render_cpu::render;
use serde_json::{Value, json};

fn compile(v: Value) -> anyhow::Result<Project> {
    story::compile(&v.to_string(), |_| panic!("external file"))
}
fn scene(layers: Value) -> Value {
    json!({"title":"Study","size":[100,100],"fps":10,"scenes":[{"duration":1,"background":"#000000","layers":layers}]})
}
fn red(p: &Project, t: f64, x: u32, y: u32) -> u8 {
    render(&p.movie, &p.assets, 48000. * t, [100, 100])
        .unwrap()
        .pixel(x, y)
        .unwrap()
        .red()
}
#[test]
fn reflected_morph_has_no_frame_gaps() {
    let p = compile(scene(
        json!([{"kind":"vector","center":[50,25],"size":[100,50],
    "d":"M0 0H30V60H0Z","morph":"M70 0H100V60H70Z","reflection":0.5}]),
    ))
    .unwrap();
    assert_eq!(p.assets.len(), 10);
    assert_eq!(red(&p, 0., 15, 10), 255);
    assert_eq!(red(&p, 0.95, 15, 10), 0);
    assert_eq!(red(&p, 0.95, 85, 10), 255);
    assert!((120..=195).contains(&red(&p, 0.95, 85, 90)));
    for i in 0..10 {
        assert_eq!(red(&p, i as f64 / 10., 15 + i * 70 / 9, 15), 255);
    }
}
#[test]
fn curved_draw_starts_blank_and_obeys_mask_and_clip() {
    let p=compile(scene(json!([
        {"kind":"vector","id":"window","size":[100,100],"d":"M10 0H90V100H10Z"},
        {"kind":"vector","size":[100,100],"mask":"window","clip":[0,0,70,100],"draw":8,"d":"M0 50 C30 50 70 50 100 50"}
    ]))).unwrap();
    assert_eq!(red(&p, 0., 20, 50), 0);
    assert_eq!(red(&p, 0.4, 20, 50), 255);
    assert_eq!(red(&p, 0.4, 58, 50), 0);
    assert_eq!(red(&p, 0.95, 58, 50), 255);
    for x in [5, 80] {
        assert_eq!(red(&p, 0.95, x, 50), 0);
    }
}
#[test]
fn material_dedup_and_look_overrides() {
    let layers: Vec<_> = ["wood", "water", "linen", "metal"]
        .iter()
        .map(|m| json!({"kind":"texture","size":[40,40],"material":m,"color":"#FF6644"}))
        .collect();
    let p=compile(json!({"title":"Swatches","looks":[{"id":"warm","background":"#102030","atmosphere":"dust","grade":{"filter":"sunset"}}],
        "scenes":[{"duration":1,"look":"warm","layers":layers},{"duration":1,"look":"warm","layers":layers,"atmosphere":"clear","grade":{"filter":"noir"}}]})).unwrap();
    assert_eq!(p.assets.len(), 4);
    let scenes = &p.movie.scenes;
    assert_eq!(scenes[0].nodes.len(), 7);
    assert_eq!(scenes[1].nodes.len(), 4);
    assert_eq!(
        scenes[1].grade.as_ref().unwrap().filter.as_deref(),
        Some("noir")
    );
    assert_eq!(scenes[0].background, scenes[1].background);
}
#[test]
fn stillwater_seeks_after_reopen() {
    let p = story::compile(include_str!("../../../examples/tarn.json"), |_| panic!()).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.aiv");
    std::fs::write(&path, p.encode().unwrap()).unwrap();
    let q = open(&path).unwrap();
    for t in [3.98, 0., 1.21, 3.98] {
        let frame = |p: &Project| render(&p.movie, &p.assets, t * 48000., [240, 135]).unwrap();
        assert_eq!(frame(&p).data(), frame(&q).data());
    }
}
#[test]
fn invalid_visuals_rejected() {
    for patch in [
        json!({"d":"M0 0 L10"}),
        json!({"d":"M0 0L5 5' onclick='bad"}),
        json!({"d":"M0 0L1001 10"}),
        json!({"reflection":1.5}),
        json!({"morph":"M0 0L1 1"}),
        json!({"draw":2,"stroke":3}),
        json!({"kind":"rect"}),
        json!({"kind":"texture","material":"wood"}),
    ] {
        let mut layer = json!({"kind":"vector","size":[50,50],"d":"M10 10H90V90Z"});
        layer
            .as_object_mut()
            .unwrap()
            .extend(patch.as_object().unwrap().clone());
        assert!(compile(scene(json!([layer]))).is_err(), "{patch}");
    }
    assert!(
        compile(json!({"title":"Missing","screenplay":{"look":"missing","lines":["A: Hi"]}}))
            .is_err()
    );
}

#[test]
fn tweens_align_reversed_outlines_and_repeat_without_gaps() {
    let mut v = scene(json!([{"kind":"vector","size":[100,100],"tween":"flip"}]));
    v["tweens"] = json!([{"id":"flip","shapes":["square","M92 92V8H8V92Z","square"],"repeat":2}]);
    let p = compile(v.clone()).unwrap();
    assert_eq!(p.assets.len(), 1);
    for i in 0..10 {
        assert_eq!(red(&p, i as f64 / 10., 10, 10), 255);
    }
    v["tweens"][0]["shapes"] = json!(["square", "circle", "square"]);
    let p = compile(v).unwrap();
    for (t, expected) in [(0., 255), (0.25, 0), (0.5, 255), (0.75, 0), (0.99, 255)] {
        assert_eq!(red(&p, t, 12, 12), expected);
        assert_eq!(red(&p, t, 50, 50), 255);
    }
}

#[test]
fn tween_validation_and_wind_limits() {
    let mut v = scene(json!([{"kind":"vector","size":[100,100],"tween":"a"}]));
    assert!(compile(v.clone()).is_err());
    for shapes in [
        json!(["star"]),
        json!(["heart", "M0 0L30 50"]),
        json!(["circle", "M0 0L1 1Z"]),
        json!(["square", "M0 0H4V6ZM2 2L4 4Z"]),
    ] {
        v["tweens"] = json!([{"id":"a","shapes":shapes}]);
        assert!(compile(v.clone()).is_err());
    }
    v["tweens"] = json!([{"id":"a","shapes":["diamond","triangle"],"repeat":2}]);
    assert!(compile(v.clone()).is_err());
    v["tweens"][0]["repeat"] = json!(1);
    assert!(compile(v.clone()).is_ok());
    v["scenes"][0]["layers"][0]["draw"] = json!(1);
    assert!(compile(v).is_err());
    let mut actor =
        scene(json!([{"kind":"character","id":"hero","character":"Aya","expression":"curious"}]));
    actor["characters"] =
        json!([{"id":"Aya","human":{"hair":"ponytail","cape":"#AA0011","wind":0}}]);
    let p = compile(actor.clone()).unwrap();
    assert!(
        p.source.contains("Object hero__tuft image") && !p.source.contains("Rotate hero__tuft")
    );
    actor["characters"][0]["human"]["wind"] = json!(1.1);
    assert!(compile(actor).is_err());
}

#[test]
fn perspective_tracks_preserve_axis_and_depth_order() {
    let mut v = scene(json!([
        {"kind":"circle","id":"near","radius":8,"center":[60,50],"z":0},
        {"kind":"circle","id":"far","radius":8,"center":[60,50],"z":1},
        {"kind":"circle","id":"fixed","radius":3,"center":[10,10],"depth":3}
    ]));
    v["scenes"][0]["lens"] = json!({"travel":[20,0,0.5]});
    let p = compile(v).unwrap();
    let s = &p.movie.scenes[0];
    let index = |id: &str| s.nodes.iter().position(|n| n.id == id).unwrap();
    assert!(index("far") < index("near"));
    for t in [0., 0.5, 1.] {
        let poses = s.poses(t * 48000.).unwrap();
        for (id, z) in [("near", 0.), ("far", 1.)] {
            let pose = poses[index(id)];
            let scale = 1. / (1. + z - 0.5 * t);
            assert!((pose.scale - scale).abs() < 0.0001);
            assert!((pose.joint[0] - (50. + (10. - 20. * t) * scale)).abs() < 0.0001);
        }
        assert_eq!(poses[index("fixed")].joint, [10., 10.]);
    }
}

#[test]
fn lens_bakes_share_padded_images_and_reopen_offline() {
    let mut v = scene(
        json!([{"kind":"image","asset":"dot","id":"orb","z":1,"size":[60,60],"cast":true,"count":2,"step":[20,0]}]),
    );
    v["art"] = json!([{"id":"dot","svg":"<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 20 20'><circle cx='10' cy='10' r='9' fill='red'/></svg>"}]);
    v["scenes"][0]["lens"] = json!({"focus":0,"aperture":8,"lighting":"moonlight"});
    let p = compile(v).unwrap();
    assert_eq!(p.assets.len(), 2);
    assert!(p.source.contains("Parent: orb_2") && p.source.contains("Move orb__shade"));
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("lens.aiv");
    std::fs::write(&file, p.encode().unwrap()).unwrap();
    let q = open(&file).unwrap();
    assert_eq!(q.assets, p.assets);
    assert_eq!(red(&q, 0.5, 50, 50), red(&p, 0.5, 50, 50));
}

#[test]
fn lens_rejects_unsafe_travel_and_conflicting_controls() {
    let mut v = scene(json!([{"kind":"rect","size":[20,20],"z":-0.5}]));
    assert!(compile(v.clone()).is_err());
    for lens in [
        json!({"travel":[0,0,0.4]}),
        json!({"travel":[0,0]}),
        json!({"focus":12}),
        json!({"aperture":33}),
        json!({"lighting":"unknown"}),
    ] {
        v["scenes"][0]["lens"] = lens;
        assert!(compile(v.clone()).is_err());
    }
    v["scenes"][0]["lens"] = json!({});
    assert!(compile(v.clone()).is_ok());
    for (field, value) in [
        ("cast", json!(true)),
        ("fixed", json!(true)),
        ("parallax", json!(1)),
        ("z", json!(11)),
    ] {
        let mut bad = v.clone();
        bad["scenes"][0]["layers"][0][field] = value;
        assert!(compile(bad).is_err());
    }
    v["scenes"][0]["camera"] = json!({});
    assert!(compile(v).is_err());
}

#[test]
fn cinematic_orbit_holds_focus_plane_and_changes_background() {
    let mut v = scene(json!([
        {"kind":"circle","id":"far","radius":8,"z":1},
        {"kind":"circle","id":"hero","radius":6,"z":0}
    ]));
    v["scenes"][0]["lens"] = json!({"preset":"orbit","fog":0.4,"rays":0.7});
    let p = compile(v).unwrap();
    let s = &p.movie.scenes[0];
    let sample = |id: &str, t: f64| {
        s.poses(t * 48000.).unwrap()[s.nodes.iter().position(|n| n.id == id).unwrap()]
    };
    assert_eq!(sample("hero", 0.).joint, sample("hero", 1.).joint);
    assert!(sample("far", 0.).joint[0] > sample("far", 1.).joint[0]);
    assert!(sample("lensFog", 0.).joint[0] > sample("lensFog", 1.).joint[0]);
    assert!(sample("lensRays", 0.).joint[0] < sample("lensRays", 1.).joint[0]);
}

#[test]
fn focus_pull_round_trips_and_seeks_without_gaps() {
    let mut v = scene(json!([{"kind":"image","asset":"tile","id":"hero","size":[40,40],"z":0}]));
    v["scenes"][0]["lens"] = json!({"focusTo":1,"aperture":24});
    v["art"] = json!([{"id":"tile","svg":"<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 40 40'><rect width='40' height='40' fill='red'/></svg>"}]);
    let p = compile(v).unwrap();
    assert_eq!(red(&p, 0., 29, 50), 0);
    assert!(red(&p, 0.95, 29, 50) > 0);
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("pull.aiv");
    std::fs::write(&file, p.encode().unwrap()).unwrap();
    let q = open(&file).unwrap();
    for t in [0.95, 0.5, 0.1, 0.3, 0.8, 0.5, 0.] {
        assert_eq!(red(&q, t, 50, 50), 255);
        assert_eq!(red(&q, t, 29, 50), red(&p, t, 29, 50));
    }
}

#[test]
fn cinema_limits_and_presets() {
    let mut v = scene(json!([{"kind":"circle","radius":8,"z":0}]));
    for lens in [
        json!({"orbit":46}),
        json!({"shutter":-1}),
        json!({"fog":2}),
        json!({"rays":1.5}),
        json!({"focusTo":1}),
        json!({"preset":"bad"}),
    ] {
        v["scenes"][0]["lens"] = lens;
        assert!(compile(v.clone()).is_err());
    }
    for preset in ["drift", "reveal", "orbit"] {
        v["scenes"][0]["lens"] = json!({"preset":preset});
        assert!(compile(v.clone()).is_ok());
    }
    v["scenes"][0]["layers"][0]["mirror"] = json!(0.6);
    assert!(compile(v).is_err());
}

#[test]
fn stock_art_is_portable_and_reused() {
    let mut layers = Vec::new();
    for prop in
        "house shop tower car bus tree pine bench table chair lamp planter tree".split_whitespace()
    {
        layers.push(
            json!({"kind":"prop","prop":prop,"center":[50,50],"style":"orchard","scale":0.3}),
        );
    }
    let mut v = scene(json!(layers));
    v["styles"] = json!([{"id":"orchard","leaf":"#66AA00"}]);
    let p = compile(v.clone()).unwrap();
    assert_eq!(p.assets.len(), 12);
    let bytes = p.encode().unwrap();
    assert_eq!(bytes, compile(v).unwrap().encode().unwrap());
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("props.aiv");
    std::fs::write(&file, bytes).unwrap();
    assert_eq!(red(&p, 0., 50, 50), red(&open(&file).unwrap(), 0., 50, 50));
}
#[test]
fn street_is_seeded() {
    let mut v = scene(json!([]));
    v["environments"] = json!([{"id":"block","landscape":"street","time":"night","seed":3}]);
    v["scenes"][0]["environment"] = json!("block");
    let a = compile(v.clone()).unwrap().encode().unwrap();
    assert_eq!(a, compile(v.clone()).unwrap().encode().unwrap());
    v["environments"][0]["seed"] = json!(42);
    assert_ne!(a, compile(v).unwrap().encode().unwrap());
}
#[test]
fn invalid_props_are_rejected() {
    for fields in [
        json!({}),
        json!({"prop":"fake"}),
        json!({"prop":"tree","floors":2}),
        json!({"prop":"bus","lit":true}),
        json!({"prop":"shop","floors":7}),
        json!({"prop":"house","floors":0}),
        json!({"prop":"tree","style":"missing"}),
        json!({"prop":"car","asset":"other"}),
        json!({"prop":"bench","color":"url(x)"}),
        json!({"kind":"circle","radius":10,"color":"#FFFFFF","prop":"lamp"}),
    ] {
        let mut l = json!({"kind":"prop","center":[50,50]});
        l.as_object_mut()
            .unwrap()
            .extend(fields.as_object().unwrap().clone());
        assert!(compile(scene(json!([l]))).is_err(), "{l}");
    }
    for styles in [
        json!([{"id":"coastal"}]),
        json!([{"id":"c"},{"id":"c"}]),
        json!([{"id":"c","wood":"red"}]),
    ] {
        let mut v = scene(json!([{"kind":"prop","prop":"lamp","center":[50,50]}]));
        v["styles"] = styles;
        assert!(compile(v).is_err());
    }
}

#[test]
fn wardrobe_keeps_identity_and_follows_the_head() {
    let mut v: Value = serde_json::from_str(include_str!("../../../examples/parade.json")).unwrap();
    let initial = v["scenes"][0].clone();
    v["scenes"].as_array_mut().unwrap().push(initial);
    let p = compile(v).unwrap();
    let assets = |id: &str| {
        p.source
            .split(&format!("Object {id} image"))
            .skip(1)
            .map(|part| {
                part.split_once("Asset: ")
                    .unwrap()
                    .1
                    .lines()
                    .next()
                    .unwrap()
                    .to_owned()
            })
            .collect::<Vec<_>>()
    };
    for id in ["mira__head", "uma__head", "dev__head", "uma__glasses"] {
        let a = assets(id);
        assert_eq!(a.len(), 3);
        assert_eq!(a[0], a[1]);
        assert_eq!(a[0], a[2]);
    }
    for id in ["mira__hat", "uma__body", "dev__hat"] {
        let a = assets(id);
        assert_ne!(a[0], a[1]);
        assert_eq!(a[0], a[2]);
    }
    assert!(
        p.source
            .contains("Object mira__hat image\n    Center: 0,-119\n    Parent: mira__head")
    );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("parade.aiv");
    std::fs::write(&file, p.encode().unwrap()).unwrap();
    let reopened = open(&file).unwrap();
    for t in [4., 1., 7.] {
        let frame = |p: &Project| render(&p.movie, &p.assets, t * 48000., [240, 135]).unwrap();
        assert_eq!(frame(&p).data(), frame(&reopened).data());
    }
}
#[test]
fn screenplay_keeps_wardrobe_after_change() {
    let mut v = json!({"title":"Test","illustration":"coastal","wardrobes":[{"id":"winter","outfit":"sweater","hat":"beanie","shirt":"{{accent}}"}],"screenplay":{"lines":[{"change":"Ava","wardrobe":"winter"},"Ava: Here!"]}});
    let p = compile(v.clone()).unwrap();
    assert_eq!(p.source.matches("Object actor_0__hat image").count(), 2);
    v["screenplay"]["lines"][0]["outfit"] = json!("tee");
    assert!(compile(v).is_err());
}
#[test]
fn reject_invalid_wardrobes_and_styles() {
    let base: Value =
        serde_json::from_str(include_str!("../../../examples/quick-wardrobe.json")).unwrap();
    for human in [
        json!({"age":"young"}),
        json!({"build":"short"}),
        json!({"hat":"crown"}),
        json!({"hatColor":"#FF4433"}),
        json!({"hat":"cap","headwear":"art"}),
        json!({"earrings":"url(x)"}),
        json!({"wardrobe":"missing"}),
    ] {
        let mut v = base.clone();
        v["characters"][0]["human"] = human;
        assert!(compile(v).is_err());
    }
    for w in [
        json!({"id":"extra","outfit":"tee","pants":"bad"}),
        json!({"id":"winter","outfit":"tee"}),
        json!({"id":"extra","outfit":"tee","hatColor":"#FFFFFF"}),
    ] {
        let mut v = base.clone();
        v["wardrobes"].as_array_mut().unwrap().push(w);
        assert!(compile(v).is_err());
    }
    let mut v = base;
    v["scenes"][0]["layers"][0] = json!({"kind":"character","wardrobe":"winter"});
    assert!(compile(v).is_err());
}

#[test]
fn closeups_seek_with_independent_lids_and_pupils() {
    let v: Value = serde_json::from_str(include_str!("../../../examples/glance.json")).unwrap();
    let p = compile(v.clone()).unwrap();
    assert!(
        p.source
            .contains("Opacity rae__face__blink from 0 to 1 from 750ms to 820ms")
    );
    assert!(p.source.contains("Move rae__face__gaze from 0,0 to 5,0"));
    assert!(
        p.source
            .contains("Opacity rae__face__lips2 from 0 to 1 from 1100ms to 1260ms")
    );
    let bytes = p.encode().unwrap();
    assert_eq!(bytes, compile(v).unwrap().encode().unwrap());
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("glance.aiv");
    std::fs::write(&path, bytes).unwrap();
    let q = open(&path).unwrap();
    for t in [4.5, 0.82, 1.17, 0., 0.82] {
        let frame = |p: &Project| render(&p.movie, &p.assets, t * 48000., [240, 135]).unwrap();
        assert_eq!(frame(&p).data(), frame(&q).data());
    }
}
#[test]
fn facial_speech_tracks_target_and_overrides_mouth() {
    let mut v = json!({"title":"Speaking","characters":[{"id":"A","human":{"features":{"iris":"#B33F55"}}}],"scenes":[{"duration":3,"layers":[{"id":"ava","kind":"character","character":"A","expression":"happy","lookAt":"dot","facial":{"mouth":"tongue"}},{"kind":"circle","id":"dot","center":[240,300],"radius":20,"color":"#FFBB44"}],"dialogue":[{"speaker":"ava","text":"Move","duration":2,"phonemes":"M UW V"}]}]});
    let p = compile(v.clone()).unwrap();
    for s in [
        "Move ava__face__gaze",
        "Object ava__face__sound1 image",
        "Object ava__face__sound2 image",
        "Opacity ava__face__blink from 0 to 1 from 1790ms to 1860ms",
    ] {
        assert!(p.source.contains(s), "{s}");
    }
    assert!(!p.source.contains("ava__face__lips"));
    v["scenes"][0]["layers"][0]["facial"]["gaze"] = json!([{"at":1,"x":0,"y":0}]);
    assert!(compile(v).is_err());
}
#[test]
fn facial_presets_and_timing_are_bounded() {
    let mut v = scene(
        json!([{"kind":"face","id":"pip","expression":"preset:aha","facial":{"blinks":[],"blend":1},"expressions":[{"at":0.1,"name":"happy"},{"at":0.2,"name":"wink"}]}]),
    );
    assert!(compile(v.clone()).is_err());
    v["facePresets"] = json!([{"id":"aha","mood":"surprised","mouth":"open"}]);
    let p = compile(v.clone()).unwrap();
    assert!(!p.source.contains("pip__blink"));
    assert!(!p.source.contains("Opacity pip__pupils"));
    assert!(!p.source.contains("Opacity pip__sockets"));
    assert!(
        p.source
            .contains("Opacity pip__lips1 from 1 to 0 from 100ms to 200ms")
    );
    for c in [
        json!({"blinks":[0.1,0.2]}),
        json!({"blinks":[0.99]}),
        json!({"blend":2}),
        json!({"gaze":[{"at":1,"x":2,"y":0}]}),
        json!({"gaze":[{"at":0.7,"x":1,"y":0},{"at":0.5,"x":0,"y":0}]}),
        json!({"brows":"bad"}),
    ] {
        let mut bad = v.clone();
        bad["scenes"][0]["layers"][0]["facial"] = c;
        assert!(compile(bad).is_err());
    }
    v["facePresets"] = json!([{"id":"aha","mood":"happy"},{"id":"aha","mood":"sad"}]);
    assert!(compile(v).is_err());
    let mut bad: Value =
        serde_json::from_str(include_str!("../../../examples/quick-face.json")).unwrap();
    bad["characters"][0]["human"]["features"]["iris"] = json!("url(x)");
    assert!(compile(bad).is_err());
}

#[test]
fn compass_views_share_art_and_seek_after_reopen() {
    let v: Value = serde_json::from_str(include_str!("../../../examples/compass.json")).unwrap();
    let p = compile(v.clone()).unwrap();
    let bytes = p.encode().unwrap();
    assert_eq!(bytes, compile(v).unwrap().encode().unwrap());
    assert!(p.source.contains("Object center__headView0 image"));
    assert!(p.source.contains("Object west__leftArmNear image"));
    assert!(
        p.source
            .contains("Opacity walker__faceRightGate from 1 to 0")
    );
    assert!(
        p.source
            .contains("Opacity walker__faceLeftGate from 0 to 1")
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("walk.aiv");
    std::fs::write(&path, bytes).unwrap();
    let q = open(&path).unwrap();
    let frame = |p: &Project, t: f64| render(&p.movie, &p.assets, t * 48000., [240, 135]).unwrap();
    for t in [6.11, 0., 2., 3.98, 5.8, 6.11] {
        assert_eq!(frame(&p, t).data(), frame(&q, t).data());
    }
    assert_ne!(frame(&p, 1.).data(), frame(&p, 2.).data());
}
#[test]
fn views_keep_accessories_and_dialogue_on_the_actor_clock() {
    let mut v: Value =
        serde_json::from_str(include_str!("../../../examples/quick-turn.json")).unwrap();
    v["characters"][0]["human"] = json!({"hair":"ponytail","glasses":"#273043","cape":"#999923","hat":"cap","scarf":"#AAA333"});
    v["scenes"][0]["layers"][0]["id"] = json!("rae");
    v["scenes"][0]["dialogue"] =
        json!([{"speaker":"rae","text":"Move","duration":2,"phonemes":"M UW V"}]);
    let p = compile(v).unwrap();
    for name in [
        "rae__hatView0",
        "rae__glassesfaceRight",
        "rae__glassesfaceLeft",
        "rae__faceRight__sound1",
        "rae__faceLeft__sound1",
        "rae__ponyYaw",
    ] {
        assert!(p.source.contains(name), "{name}");
    }
}
#[test]
fn reject_invalid_directions_and_turns() {
    let mut base: Value =
        serde_json::from_str(include_str!("../../../examples/quick-turn.json")).unwrap();
    for layer in [
        json!({"kind":"character","facing":"left"}),
        json!({"kind":"character","character":"Rae","facing":"auto"}),
        json!({"kind":"character","character":"Rae","facing":"west"}),
        json!({"kind":"character","character":"Rae","facing":"left","head":"right"}),
        json!({"kind":"character","character":"Rae","turns":[{"at":1,"facing":"auto"}]}),
        json!({"kind":"character","character":"Rae","turns":[{"at":7,"facing":"left"}]}),
        json!({"kind":"character","character":"Rae","turns":[{"at":0.01,"facing":"back"}]}),
        json!({"kind":"character","character":"Rae","turns":[{"at":1,"facing":"left"},{"at":1,"facing":"right"}]}),
        json!({"kind":"character","character":"Rae","facing":"auto","walkPath":[[0,0],[10,0]],"turns":[{"at":1,"facing":"back"}]}),
        json!({"kind":"circle","radius":10,"color":"#FFFFFF","facing":"back"}),
    ] {
        base["scenes"][0]["layers"][0] = layer;
        assert!(
            compile(base.clone()).is_err(),
            "{}",
            base["scenes"][0]["layers"][0]
        );
    }
}

#[test]
fn hurdles_reopens_and_seeks_across_moves() {
    let v: Value = serde_json::from_str(include_str!("../../../examples/hurdles.json")).unwrap();
    let p = compile(v.clone()).unwrap();
    let bytes = p.encode().unwrap();
    assert_eq!(bytes, compile(v).unwrap().encode().unwrap());
    assert!(p.source.contains("to 572.5,298 from 1945ms to 2000ms"));
    assert!(p.source.contains("to 920,286 from 4545ms to 4650ms"));
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("route.aiv");
    std::fs::write(&path, bytes).unwrap();
    let q = open(&path).unwrap();
    for t in [6.4, 0., 2., 3.5, 1.45, 2.] {
        let frame = |p: &Project| render(&p.movie, &p.assets, t * 48000., [240, 135]).unwrap();
        assert_eq!(frame(&p).data(), frame(&q).data());
    }
}
#[test]
fn movements_reverse_and_carry_final_posture() {
    let v = json!({"title":"Route","characters":[{"id":"Rae","human":{}}],"scenes":[{"duration":6,"layers":[
 {"kind":"character","id":"runner","character":"Rae","center":[300,410],"moves":[
 {"action":"walk","to":[550,380],"at":2},{"action":"run","to":[300,410],"at":3.5},{"action":"sit","at":4}]},
 {"kind":"character","id":"climber","character":"Rae","center":[815,510],"moves":[{"action":"climb","to":[815,310],"steps":6,"at":3}]}]},
 {"duration":1,"carry":["runner","climber"]}]});
    let p = compile(v).unwrap();
    let frame = |t: f64| render(&p.movie, &p.assets, t * 48000., [320, 180]).unwrap();
    assert_eq!(frame(5.9).data(), frame(6.1).data());
    assert_ne!(frame(0.).data(), frame(6.1).data());
}
#[test]
fn invalid_moves_are_rejected() {
    let mut v: Value =
        serde_json::from_str(include_str!("../../../examples/quick-moves.json")).unwrap();
    for moves in [
        json!([]),
        json!([{"action":"run","at":1}]),
        json!([{"action":"walk","to":[200,390],"steps":0,"at":2}]),
        json!([{"action":"jump","height":-5,"at":1}]),
        json!([{"action":"sit","at":1},{"action":"stand","at":1}]),
        json!([{"action":"stand","at":5}]),
        json!([{"action":"climb","to":[300,210],"at":1}]),
        json!([{"action":"stairs","to":[400,390],"at":1}]),
        json!([{"action":"run","at":1,"steps":20,"to":[560,390]},{"action":"walk","at":3,"steps":20,"to":[700,390]}]),
    ] {
        v["scenes"][0]["layers"][1]["moves"] = moves;
        assert!(compile(v.clone()).is_err());
    }
}
#[test]
fn arrival_is_seekable_and_deterministic() {
    let v: Value = serde_json::from_str(include_str!("../../../examples/arrival.json")).unwrap();
    let p = compile(v.clone()).unwrap();
    let bytes = p.encode().unwrap();
    assert_eq!(bytes, compile(v).unwrap().encode().unwrap());
    assert!(p.source.contains("entry__open6"));
    assert!(p.source.contains("to 490,292.6 ")); // jump apex
    assert!(p.source.contains("to 880,310 ")); // upper landing
    assert!(p.source.contains("to 1080,374.2 ")); // seated on the scaled slat
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("arrival.aiv");
    std::fs::write(&path, bytes).unwrap();
    let q = open(&path).unwrap();
    let frame = |p: &Project, t: f64| render(&p.movie, &p.assets, t * 48000., [320, 180]).unwrap();
    for t in [8.9, 0., 2., 5.9, 8.44, 8.9] {
        assert_eq!(frame(&p, t).data(), frame(&q, t).data());
    }
    assert_ne!(frame(&p, 8.4).data(), frame(&p, 8.9).data());
}
#[test]
fn invalid_destinations_are_rejected() {
    let v: Value = serde_json::from_str(include_str!("../../../examples/quick-go.json")).unwrap();
    assert!(compile(v.clone()).is_ok());
    for (i, field, value) in [
        (2, "goTo", json!("missing")),
        (2, "moves", json!([])),
        (2, "facing", json!("left")),
        (1, "rotation", json!(45)),
        (1, "count", json!(2)),
        (1, "center", json!([820, 200])),
        (0, "surface", json!("stairs")),
        (0, "id", json!("seat")),
        (0, "surface", json!("wall")),
    ] {
        let mut bad = v.clone();
        bad["scenes"][0]["layers"][i][field] = value;
        assert!(compile(bad).is_err(), "{field}");
    }
}
#[test]
fn descend_to_a_prop_and_reject_blocked_route() {
    let mut v = json!({"title":"Return","characters":[{"id":"Rae","human":{}}],"scenes":[{"duration":5,"layers":[
 {"kind":"rect","center":[960,610],"size":[640,220],"surface":"ground"},
 {"kind":"rect","center":[470,650],"size":[60,180],"step":[60,-30],"count":3},
 {"kind":"prop","prop":"lamp","id":"light","center":[100,470]},
 {"kind":"character","character":"Rae","center":[920,330],"goTo":"light"}]}]});
    let p = compile(v.clone()).unwrap();
    assert!(p.source.contains("to 410,400 "));
    v["scenes"][0]["layers"]
        .as_array_mut()
        .unwrap()
        .push(json!({"kind":"rect","surface":"obstacle","center":[310,490],"size":[60,200]}));
    assert!(compile(v).is_err());
}

#[test]
fn ensemble_reopens_and_seeks_across_contacts() {
    let v: Value = serde_json::from_str(include_str!("../../../examples/together.json")).unwrap();
    let p = compile(v.clone()).unwrap();
    let bytes = p.encode().unwrap();
    assert_eq!(bytes, compile(v).unwrap().encode().unwrap());
    assert!(p.source.contains("Move ball from"));
    assert!(p.source.contains("Rotate Mira__leftForearm"));
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ensemble.aiv");
    std::fs::write(&path, bytes).unwrap();
    let q = open(&path).unwrap();
    let frame = |p: &Project, t: f64| render(&p.movie, &p.assets, t * 48000., [320, 180]).unwrap();
    for t in [6., 1.5, 4., 8.5, 11., 5.1, 6.9, 6.] {
        assert_eq!(frame(&p, t).data(), frame(&q, t).data());
    }
    assert_ne!(frame(&p, 5.1).data(), frame(&p, 6.9).data());
}

#[test]
fn reject_ambiguous_ensemble_cues() {
    let mut v: Value =
        serde_json::from_str(include_str!("../../../examples/quick-pair.json")).unwrap();
    assert!(compile(v.clone()).is_ok());
    for cue in [
        json!({"action":"hug","cast":["a","a"]}),
        json!({"action":"walk","cast":["a"]}),
        json!({"action":"talk","cast":["a","b","c"]}),
        json!({"action":"pass","cast":["a","b"],"object":"missing"}),
        json!({"action":"pass","cast":["a","b"]}),
        json!({"action":"hug","cast":["a","b"],"direction":"left"}),
        json!({"action":"walk","cast":["a","b"],"object":"ball"}),
    ] {
        v["scenes"][0]["ensemble"] = cue;
        assert!(compile(v.clone()).is_err());
    }
}

#[test]
fn relay_preserves_handoffs_when_reopened_and_scrubbed() {
    let v: Value = serde_json::from_str(include_str!("../../../examples/relay.json")).unwrap();
    let p = compile(v.clone()).unwrap();
    let bytes = p.encode().unwrap();
    assert_eq!(bytes, compile(v).unwrap().encode().unwrap());
    assert_eq!(p.source.matches("Object spark rect").count(), 2);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("relay.aiv");
    std::fs::write(&path, bytes).unwrap();
    let q = open(&path).unwrap();
    let frame = |p: &Project, t: f64| render(&p.movie, &p.assets, t * 48000., [320, 180]).unwrap();
    for t in [6., 3.75, 8.25, 5.99, 11.9, 0., 6.01, 3.75] {
        assert_eq!(frame(&p, t).data(), frame(&q, t).data());
    }
    assert_ne!(frame(&p, 4.5).data(), frame(&p, 9.).data());
}
#[test]
fn sequence_requires_unambiguous_state() {
    let v: Value =
        serde_json::from_str(include_str!("../../../examples/quick-chain.json")).unwrap();
    assert!(compile(v.clone()).is_ok());
    for (i, cue) in [
        (0, json!({"continue":true,"actions":["wait"]})),
        (0, json!({"cast":["A","A"],"actions":["meet"]})),
        (
            0,
            json!({"cast":["A","B"],"object":"ball","owner":"C","actions":["pass"]}),
        ),
        (0, json!({"cast":["A","B"],"actions":["pass"]})),
        (
            0,
            json!({"cast":["A","B"],"object":"ball","actions":["handshake"]}),
        ),
        (
            1,
            json!({"continue":true,"cast":["Ana","Leo"],"actions":["pass"]}),
        ),
        (1, json!({"continue":true,"actions":[]})),
        (
            1,
            json!({"continue":true,"actions":["pass","pass","pass","pass","pass"]}),
        ),
    ] {
        let mut bad = v.clone();
        bad["scenes"][i]["sequence"] = cue;
        assert!(compile(bad).is_err());
    }
    let mut gap = v;
    gap["scenes"].as_array_mut().unwrap().insert(
        1,
        json!({"duration":1,"layers":[{"kind":"circle","radius":10,"color":"#FFFFFF"}]}),
    );
    assert!(compile(gap).is_err());
}

#[test]
fn auto_camera_cuts_reopen_and_seek() {
    let v: Value = serde_json::from_str(include_str!("../../../examples/glow.json")).unwrap();
    let p = compile(v.clone()).unwrap();
    let bytes = p.encode().unwrap();
    assert_eq!(bytes, compile(v).unwrap().encode().unwrap());
    for at in [2000, 4000, 6000, 8250] {
        assert!(
            p.source
                .contains(&format!("from {}ms to {at}ms ease linear", at - 1))
        );
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("glow.aiv");
    std::fs::write(&path, bytes).unwrap();
    let q = open(&path).unwrap();
    let frame = |p: &Project, t: f64| render(&p.movie, &p.assets, t * 48000., [320, 180]).unwrap();
    for t in [8.25, 1.99, 2., 6., 4., 11., 4.] {
        assert_eq!(frame(&p, t).data(), frame(&q, t).data());
    }
    assert_ne!(frame(&p, 5.99).data(), frame(&p, 6.).data());
}

#[test]
fn auto_camera_rejects_conflicts() {
    let mut v: Value =
        serde_json::from_str(include_str!("../../../examples/quick-cut.json")).unwrap();
    for pace in ["balanced", "calm", "brisk"] {
        v["scenes"][0]["camera"] = json!({"auto":pace});
        assert!(compile(v.clone()).is_ok());
    }
    for c in [
        json!({"auto":"rapid"}),
        json!({"auto":"brisk","zoom":2}),
        json!({"auto":"calm","follow":"speaker"}),
        json!({"auto":"balanced","frame":["Pia"]}),
    ] {
        v["scenes"][0]["camera"] = c;
        assert!(compile(v.clone()).is_err());
    }
    assert!(compile(json!({"title":"Empty","scenes":[{"duration":3,"camera":{"auto":"calm"},"layers":[{"kind":"circle","radius":20,"color":"#FFFFFF"}]}]})).is_err());
}

#[test]
fn cast_scripts_expand_recompile_and_reopen() {
    let script = include_str!("../../../examples/keepsake.cast");
    let (raw, plan) = story::compile_with_plan(script, |_| panic!("external file")).unwrap();
    let plan = plan.unwrap();
    assert_eq!(plan.shots.len(), 2);
    let expanded: Value = serde_json::from_str(&plan.storyboard).unwrap();
    assert_eq!(
        expanded["scenes"][0]["sequence"]["actions"][1]["emotion"],
        "curious"
    );
    assert_eq!(expanded["scenes"][1]["sequence"]["continue"], true);
    assert_eq!(
        raw.encode().unwrap(),
        compile(expanded).unwrap().encode().unwrap()
    );
    let v: Value = serde_json::from_str(include_str!("../../../examples/keepsake.json")).unwrap();
    let p = compile(v).unwrap();
    assert_eq!(p.source.matches("Object parcel rect").count(), 2);
    assert!(
        p.source
            .lines()
            .filter(|line| line.contains("Scale cameraView"))
            .next_back()
            .unwrap()
            .contains(" to 1 from ")
    );
    assert!(p.source.contains("Object cameraPan group"));
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("cast.aiv");
    std::fs::write(&path, p.encode().unwrap()).unwrap();
    let q = open(&path).unwrap();
    for t in [10., 2., 6., 0., 9.] {
        let frame = |p: &Project| render(&p.movie, &p.assets, t * 48000., [320, 180]).unwrap();
        assert_eq!(frame(&p).data(), frame(&q).data());
    }
}

#[test]
fn cast_scripts_split_preserve_text_and_validate_ownership() {
    let script = format!(
        "Cast Sam and Lin\n{}Lin (happy): Wait: café!\nLin gives Sam a ball.\nSam gives Lin the ball.",
        "They wait.\n".repeat(8)
    );
    let (_, plan) = story::compile_with_plan(&script, |_| panic!("external file")).unwrap();
    let expanded: Value = serde_json::from_str(&plan.unwrap().storyboard).unwrap();
    assert_eq!(expanded["scenes"][0]["sequence"]["owner"], "Lin");
    assert_eq!(
        expanded["scenes"][1]["sequence"]["actions"][0]["text"],
        "Wait: café!"
    );
    assert_eq!(expanded["scenes"][1]["sequence"]["continue"], true);
    for bad in [
        "They fly.",
        "Sam (excited): Hi",
        "Lin: ",
        "Tom: Hi",
        "Sam gives Sam a ball.",
        "Sam gives Lin a ball.\nSam gives Lin the ball.",
        "Lin gives Sam a star.\nSam gives Lin a box.",
        "They shake hands.\nSam gives Lin a star.",
        "Scene city at night",
        "Scene forest for 3s\nThey meet.",
    ] {
        let input = format!("Cast Sam and Lin\n{bad}");
        assert!(story::expand(&input).is_err(), "{bad}");
    }
    assert!(story::expand("Cast Lin and Lin\nThey wait.").is_err());
}

#[test]
fn multilingual_recordings_drive_cast_and_round_trip() {
    let input = include_str!("../../../examples/chime.json");
    let load = |name: &str| {
        Ok(match name {
            "gift" => include_bytes!("../../../examples/gift.wav").to_vec(),
            "thanks" => include_bytes!("../../../examples/thanks.wav").to_vec(),
            _ => panic!("unexpected asset {name}"),
        })
    };
    let (movie, plan) = story::compile_with_plan(input, load).unwrap();
    let plan = plan.unwrap();
    let board: Value = serde_json::from_str(&plan.storyboard).unwrap();
    assert!(board.get("voices").is_none());
    let scene = &board["scenes"][0];
    assert_eq!(scene["duration"], 10.15);
    assert_eq!(scene["sequence"]["actions"][1]["voice"], "gift");
    assert_eq!(scene["sequence"]["actions"][3]["voice"], "thanks");
    assert!(plan.shots[0].ends_with("10.15s"));
    for key in ["gift", "thanks", "@Latin", "@Devanagari", "@Bengali"] {
        assert!(movie.assets.contains_key(key), "{key}");
    }
    assert!(movie.source.contains("caption1__run2"));
    let bytes = movie.encode().unwrap();
    assert_eq!(
        bytes,
        story::compile(&plan.storyboard, load)
            .unwrap()
            .encode()
            .unwrap()
    );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("local.aiv");
    std::fs::write(&file, bytes).unwrap();
    let other = open(&file).unwrap();
    for t in [7., 2., 0.] {
        let frame = |p: &Project| render(&p.movie, &p.assets, t * 48000., [320, 180]).unwrap();
        assert_eq!(frame(&movie).data(), frame(&other).data());
    }
    let p =
        compile(serde_json::from_str(include_str!("../../../examples/quick-voice.json")).unwrap())
            .unwrap();
    assert!(p.assets.contains_key("@MeeteiMayek"));
}

#[test]
fn cast_rejects_bad_voice_queues_and_unsupported_glyphs() {
    let mut v = json!({"title":"Voices","directions":"Cast Ann and Ben\nAnn: One.\nAnn: Two."});
    for bad in [
        json!({}),
        json!({"Ann":[]}),
        json!({"Ann":["one"]}),
        json!({"Ann":["a","b","c"]}),
        json!({"Bob":["one"]}),
        json!({"Ann":["../one","two"]}),
    ] {
        v["voices"] = bad;
        assert!(compile(v.clone()).is_err());
    }
    v["voices"] = json!({"Ann":["bad","bad"]});
    assert!(story::compile(&v.to_string(), |_| Ok(vec![1, 2])).is_err());
    assert!(story::compile(&v.to_string(), |_| anyhow::bail!("missing")).is_err());
    assert!(
        compile(json!({"title":"Unsupported","directions":"Cast Ann and Ben\nAnn: 你好"})).is_err()
    );
}

#[test]
fn profiles_costumes_and_acting_survive_expansion() {
    let input = include_str!("../../../examples/summit.json");
    let (p, plan) = story::compile_with_plan(input, |_| panic!("external asset")).unwrap();
    let board: Value = serde_json::from_str(&plan.unwrap().storyboard).unwrap();
    assert_eq!(
        board["scenes"][0]["sequence"]["actions"][2]["gesture"],
        "explain"
    );
    assert_eq!(board["scenes"][1]["sequence"]["costumes"]["Rae"], "winter");
    assert_eq!(board["scenes"][2]["sequence"]["continue"], true);
    assert_eq!(p.source.matches("Object Rae__hat image").count(), 2);
    assert_eq!(
        p.encode().unwrap(),
        compile(board).unwrap().encode().unwrap()
    );

    let mut v: Value =
        serde_json::from_str(include_str!("../../../examples/quick-profile.json")).unwrap();
    v["directions"] = json!(
        "Cast Lin and Kai\nLin wears red.\nKai: Ready?\nScene forest at night\nLin wears default.\nKai: Ready?"
    );
    let twin = compile(v.clone()).unwrap();
    let style = v["profiles"]["twin"].clone();
    v["characters"] = json!([{"id":"Lin","human":style},{"id":"Kai","human":style}]);
    assert_eq!(twin.source, compile(v).unwrap().source);
}

#[test]
fn dialogue_gestures_follow_punctuation_and_allow_overrides() {
    let make = |label: &str| {
        compile(
            json!({"title":"Acting","directions":format!("Cast Lin and Kai\nLin {label}: Ready?")}),
        )
        .unwrap()
    };
    let auto = make("(neutral)");
    assert_eq!(auto.source, make("(neutral, ask)").source);
    let frame = |p: &Project| render(&p.movie, &p.assets, 0.75 * 48000., [320, 180]).unwrap();
    for gesture in ["still", "cheer", "explain", "quiet"] {
        let other = make(&format!("(neutral, {gesture})"));
        assert_ne!(frame(&auto).data(), frame(&other).data(), "{gesture}");
    }
}

#[test]
fn reject_bad_profiles_costumes_and_gestures() {
    for body in [
        "Lin wears missing.\nThey wait.",
        "Kai wears red.\nKai wears red.\nThey wait.",
        "Jay wears red.\nThey wait.",
        "They wait.\nLin wears red.",
        "Kai (happy, fly): Hi",
    ] {
        let mut v: Value =
            serde_json::from_str(include_str!("../../../examples/quick-profile.json")).unwrap();
        v["directions"] = json!(format!("Cast Lin and Kai\n{body}"));
        assert!(compile(v).is_err(), "{body}");
    }
    for character in [
        json!({"id":"Lin","profile":"absent"}),
        json!({"id":"Lin","profile":"twin","human":{}}),
    ] {
        let mut v: Value =
            serde_json::from_str(include_str!("../../../examples/quick-profile.json")).unwrap();
        v["characters"][0] = character;
        assert!(compile(v).is_err());
    }
}

#[test]
fn cast_group_reopens_and_seeks_across_arrivals() {
    let input = include_str!("../../../examples/crew.json");
    let (p, plan) = story::compile_with_plan(input, |_| panic!("external asset")).unwrap();
    let board: Value = serde_json::from_str(&plan.unwrap().storyboard).unwrap();
    assert_eq!(
        board["scenes"][0]["sequence"]["cast"],
        json!(["Ivy", "Kai", "Zoe"])
    );
    assert_eq!(
        board["scenes"][0]["sequence"]["actions"][2],
        json!({"enter":"Zoe"})
    );
    assert_eq!(board["scenes"][1]["sequence"]["continue"], true);
    let bytes = p.encode().unwrap();
    assert_eq!(bytes, compile(board).unwrap().encode().unwrap());
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("actors.aiv");
    std::fs::write(&path, bytes).unwrap();
    let reopened = open(&path).unwrap();
    for t in [11., 0., 5.7, 2.3, 8.5] {
        let frame = |project: &Project| {
            render(&project.movie, &project.assets, t * 48000., [320, 180]).unwrap()
        };
        assert_eq!(frame(&p).data(), frame(&reopened).data());
    }
}

#[test]
fn cast_group_validates_presence_across_cuts() {
    for bad in [
        "Cast A, B, C, D, E, F, G\nThey wait.",
        "Cast A, B, A\nThey enter.",
        "Cast A, B, C\nC: Too early.\nScene city at night\nC enters.",
        "Cast A, B, C\nC exits.\nScene forest at day\nC: Too late.",
        "Cast A, B, C\nA gives B a star.\nA gives C the star.",
        "Cast A, B, C\nThey shake hands.",
        "Cast A, B, C\nD enters.",
        "Cast A, B, C\nA enters.\nA enters.",
        "Cast A, B, C\nThey exit.\nB exits.",
    ] {
        assert!(story::expand(bad).is_err(), "{bad}");
    }
    for script in [
        "Cast A, B, C, D, E, F\nThey enter.\nF: Welcome!\nThey exit.",
        "Cast A, B, C\nC exits.\nScene city at night\nC enters.\nC: Back!",
    ] {
        story::compile(script, |_| panic!("external file")).unwrap();
    }
    let board = serde_json::from_str(include_str!("../../../examples/quick-group.json")).unwrap();
    compile(board).unwrap();
}

#[test]
fn seated_relay_round_trip_and_continuity() {
    let input = include_str!("../../../examples/roundtable.json");
    let (p, plan) = story::compile_with_plan(input, |_| panic!("external file")).unwrap();
    let board: Value = serde_json::from_str(&plan.unwrap().storyboard).unwrap();
    let actions = &board["scenes"][1]["sequence"]["actions"];
    assert_eq!(actions[1], json!({"pass":"Bea"}));
    assert_eq!(actions[2], json!({"pass":"Max"}));
    let bytes = p.encode().unwrap();
    assert_eq!(bytes, compile(board).unwrap().encode().unwrap());
    let a = &p.movie.scenes[0];
    let b = &p.movie.scenes[1];
    for id in ["Ari", "Bea", "Max", "parcel"] {
        let first = a.nodes.iter().find(|n| n.id == id).unwrap();
        let second = b.nodes.iter().find(|n| n.id == id).unwrap();
        assert_eq!(first.moves.last().unwrap().to, second.center);
    }
    assert_eq!(p.source.matches("Object seat3 image").count(), 2);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("relay.aiv");
    std::fs::write(&path, bytes).unwrap();
    let q = open(&path).unwrap();
    for t in [8.93, 4.95, 1.57, 7.33, 0.] {
        let frame = |p: &Project| render(&p.movie, &p.assets, t * 48000., [320, 180]).unwrap();
        assert_eq!(frame(&p).data(), frame(&q).data());
    }
    compile(serde_json::from_str(include_str!("../../../examples/quick-seat.json")).unwrap())
        .unwrap();
}

#[test]
fn cast_validates_seats_and_relay_ownership() {
    for body in [
        "A stands.",
        "D sits.",
        "They sit.\nA sits.",
        "A sits.\nThey part.",
        "B sits.\nA gives C a star.",
        "A gives C a star.\nB gives A the star.",
    ] {
        assert!(
            story::expand(&format!("Cast A, B, C\n{body}")).is_err(),
            "{body}"
        );
    }
    let script = format!(
        "Cast A, B, C\n{}C gives A a star.\nA gives C the star.",
        "They wait.\n".repeat(7)
    );
    let (p, plan) = story::compile_with_plan(&script, |_| panic!("asset")).unwrap();
    assert_eq!(p.movie.scenes.len(), 2);
    let board: Value = serde_json::from_str(&plan.unwrap().storyboard).unwrap();
    assert_eq!(
        board["scenes"][1]["sequence"]["actions"][0],
        json!({"pass":"A"})
    );
}

#[test]
fn close_obstacles_share_a_jump_in_both_directions() {
    for reverse in [false, true] {
        let mut v: Value =
            serde_json::from_str(include_str!("../../../examples/quick-go.json")).unwrap();
        let layers = v["scenes"][0]["layers"].as_array_mut().unwrap();
        if reverse {
            layers[1]["center"] = json!([160, 525]);
            layers[2]["center"] = json!([940, 390]);
        }
        layers.push(json!({"kind":"rect","surface":"obstacle","center":[440,560],"size":[40,40]}));
        layers.push(json!({"kind":"rect","surface":"obstacle","center":[510,550],"size":[40,60]}));
        assert!(compile(v.clone()).unwrap().source.contains("to 475,259 "));
        v["scenes"][0]["layers"][4]["size"] = json!([180, 60]);
        v["scenes"][0]["layers"][4]["center"] = json!([565, 550]);
        assert!(compile(v).is_err());
    }
}

#[test]
fn indoor_routes_expand_recompile_and_seek() {
    let input = include_str!("../../../examples/afterhours.json");
    let (p, plan) = story::compile_with_plan(input, |_| panic!("external file")).unwrap();
    let board: Value = serde_json::from_str(&plan.unwrap().storyboard).unwrap();
    for (scene, target) in
        board["scenes"]
            .as_array()
            .unwrap()
            .iter()
            .zip(["roomTable", "roomSeat", "roomDoor"])
    {
        assert_eq!(scene["layers"][0]["goTo"], target);
    }
    let bytes = p.encode().unwrap();
    assert_eq!(bytes, compile(board).unwrap().encode().unwrap());
    assert!(p.source.contains("Object roomDoor__open6 image"));
    assert_eq!(p.source.matches("Object roomSeat image").count(), 1);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("rooms.aiv");
    std::fs::write(&path, bytes).unwrap();
    let reopened = open(&path).unwrap();
    for time in [10.9, 2.7, 6.8, 7.5, 0.] {
        let frame = |p: &Project| render(&p.movie, &p.assets, time * 48000., [320, 180]).unwrap();
        assert_eq!(frame(&p).data(), frame(&reopened).data());
    }
    compile(serde_json::from_str(include_str!("../../../examples/quick-room.json")).unwrap())
        .unwrap();
}

#[test]
fn indoor_weather_stays_outside_and_crowds_leave_space() {
    let room = |weather: &str| {
        compile(json!({"title":"Rain","environments":[{"id":"inside","landscape":"cafe","weather":weather}],"scenes":[{"environment":"inside","duration":2,"layers":[]}]})).unwrap()
    };
    let frame = |p: &Project| render(&p.movie, &p.assets, 31200., [320, 180]).unwrap();
    let dry = frame(&room("clear"));
    for weather in ["rain", "snow"] {
        let wet = frame(&room(weather));
        let mut changed = 0;
        for y in 0..180 {
            for x in 0..320 {
                if wet.pixel(x, y) != dry.pixel(x, y) {
                    assert!((97..=223).contains(&x) && (22..=97).contains(&y));
                    changed += 1;
                }
            }
        }
        assert!(changed > 0);
    }
    let group = compile(
        json!({"title":"Study","directions":"Cast A, B, C\nScene library at day\nThey sit."}),
    )
    .unwrap();
    assert!(group.source.contains("Object seat3 image"));
    assert!(!group.source.contains("Object roomTable image"));
}

#[test]
fn indoor_directions_reject_ambiguous_destinations() {
    for script in [
        "Scene city\nJay walks to the door",
        "Scene cafe\nJay walks to the chair\nAri waves",
        "Scene classroom\nJay walks to the sofa",
    ] {
        assert!(
            compile(json!({"title":"Invalid","directions":script})).is_err(),
            "{script}"
        );
    }
    let actor = json!({"kind":"character","character":"Mira","goTo":"roomSeat","center":[900,410]});
    assert!(compile(json!({"title":"Occupied","characters":[{"id":"Mira","human":{}}],"environments":[{"id":"inside","landscape":"library"}],"scenes":[{"environment":"inside","duration":4,"layers":[actor,actor]}]})).is_err());
}

#[test]
fn named_rooms_preserve_seats_and_routes() {
    let (p, plan) = story::compile_with_plan(
        include_str!("../../../examples/rendezvous.json"),
        |_| panic!(),
    )
    .unwrap();
    let board: Value = serde_json::from_str(&plan.unwrap().storyboard).unwrap();
    assert_eq!(
        p.encode().unwrap(),
        compile(board.clone()).unwrap().encode().unwrap()
    );
    for (i, who) in ["Mira", "Kai"].iter().enumerate() {
        let layers = &board["scenes"][i]["layers"];
        assert_eq!(layers[1]["character"], *who);
        assert_eq!(layers[1]["goTo"], "item_west");
        assert_eq!(layers[4]["goTo"], "item_east");
        assert!(layers[1]["center"][0].as_f64().unwrap() < 384.);
        assert!(layers[4]["center"][0].as_f64().unwrap() > 896.);
    }
    assert!(!p.source.contains("Object roomTable "));
    let q =
        compile(serde_json::from_str(include_str!("../../../examples/quick-layout.json")).unwrap())
            .unwrap();
    assert!(q.source.contains("Object item_exit__open6 image"));
}
#[test]
fn named_rooms_reject_conflicts() {
    for cue in [
        "Place door west at 72%",
        "Place table desk at 41%",
        "Place chair home at 91%",
        "Mira walks to lost",
        "Mira walks to west\nKai walks to west",
        "Mira waves",
        "Place sofa low at 70%",
        "Place door east at 75%\nMira walks to west\nMira walks to east",
    ] {
        assert!(compile(json!({"title":"Invalid","directions":format!("Scene lounge\nPlace chair west at 30%\n{cue}")})).is_err(),"{cue}");
    }
    assert!(
        compile(json!({"title":"Invalid","directions":"Scene forest\nPlace chair seat at 40%"}))
            .is_err()
    );
}

#[test]
fn linked_rooms_round_trip_and_seek() {
    let (p, plan) = story::compile_with_plan(
        include_str!("../../../examples/crossing.json"),
        |_| panic!(),
    )
    .unwrap();
    let board: Value = serde_json::from_str(&plan.unwrap().storyboard).unwrap();
    assert_eq!(
        p.encode().unwrap(),
        compile(board.clone()).unwrap().encode().unwrap()
    );
    let s = &board["scenes"];
    assert_eq!(s[1]["layers"][2]["resumeFrom"], "visitor0");
    assert_eq!(s[1]["layers"][2]["exitDoor"], true);
    assert_eq!(s[2]["layers"][0]["openDoor"], true);
    assert_eq!(
        s[2]["layers"][2]["center"][0],
        s[2]["layers"][0]["center"][0]
    );
    assert_eq!(s[3]["weather"], "rain");
    assert_eq!(s[3]["carry"], json!(["visitor1"]));
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("linked.aiv");
    std::fs::write(&path, p.encode().unwrap()).unwrap();
    let q = open(&path).unwrap();
    for at in [10.5, 3., 2.99, 6., 5.99, 9., 0.] {
        let frame = |p: &Project| render(&p.movie, &p.assets, at * 48000., [320, 180]).unwrap();
        assert_eq!(frame(&p).data(), frame(&q).data());
    }
    compile(serde_json::from_str(include_str!("../../../examples/quick-continue.json")).unwrap())
        .unwrap();
    compile(json!({"title":"Return","directions":"Scene cafe\nPlace chair west at 30%\nPlace chair east at 70%\nMira walks to east\nContinue for 1s\nContinue for 3s\nMira walks to west"})).unwrap();
}

#[test]
fn linked_rooms_reject_invalid_routes() {
    for cue in [
        "Continue for 2s",
        "Scene city\nContinue",
        "Scene cafe\nPlace table desk at 60%\nJay exits via desk",
        "Scene cafe\nPlace chair seat at 40%\nContinue\nJay walks to seat",
        "Scene library\nPlace chair seat at 40%\nPlace door hall at 80%\nJay enters via hall to seat",
        "Scene cafe\nPlace door hall at 80%\nJay exits via hall\nScene library\nPlace door side at 20%\nPlace chair seat at 70%\nJay enters via side to seat",
        "Scene cafe\nPlace chair a at 30%\nPlace chair b at 70%\nJay walks to a\nAri walks to b\nContinue\nAri walks to a",
    ] {
        assert!(
            compile(json!({"title":"Invalid","directions":cue})).is_err(),
            "{cue}"
        );
    }
}

#[test]
fn objects_follow_visitors_and_stay_on_tables() {
    let (p, plan) =
        story::compile_with_plan(include_str!("../../../examples/parcel.json"), |_| panic!())
            .unwrap();
    let board: Value = serde_json::from_str(&plan.unwrap().storyboard).unwrap();
    assert_eq!(
        p.encode().unwrap(),
        compile(board.clone()).unwrap().encode().unwrap()
    );
    let items: Vec<_> = board["scenes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| {
            s["layers"]
                .as_array()
                .unwrap()
                .iter()
                .find(|l| l["id"] == "object_gift")
                .unwrap()
        })
        .collect();
    assert_eq!(items[0]["center"], items[1]["center"]);
    assert_eq!(items[1]["exchange"], "take");
    assert_eq!(items[2]["heldBy"], "visitor0");
    assert_eq!(items[3]["heldBy"], "visitor1");
    assert_eq!(items[4]["exchange"], "put");
    assert_eq!(items[4]["center"], items[5]["center"]);
    assert!(items[5].get("heldBy").is_none());
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("delivery.aiv");
    std::fs::write(&path, p.encode().unwrap()).unwrap();
    let q = open(&path).unwrap();
    for at in [10.5, 3., 2.4, 7., 6.99, 9., 0.] {
        let frame = |p: &Project| render(&p.movie, &p.assets, at * 48000., [320, 180]).unwrap();
        assert_eq!(frame(&p).data(), frame(&q).data());
    }
    compile(serde_json::from_str(include_str!("../../../examples/quick-object.json")).unwrap())
        .unwrap();
}

#[test]
fn objects_reject_wrong_owner_and_occupied_destinations() {
    for cue in [
        "Ari carries book",
        "Mira carries gift\nMira carries book",
        "Place cup on desk\nPlace book on desk",
        "Mira carries undeclaredItem",
        "Place gift on chair",
        "Mira carries book\nContinue\nMira puts gift on desk",
        "Mira takes gift from desk",
        "Place cup on desk\nContinue\nMira takes book from desk",
        "Mira carries book\nPlace gift on desk\nContinue\nMira puts book on desk",
    ] {
        assert!(compile(json!({"title":"Invalid","directions":format!("Scene cafe\nPlace chair chair at 20%\nPlace table desk at 70%\nMira walks to desk\n{cue}")})).is_err(),"{cue}");
    }
}

#[test]
fn named_svg_copies_follow_the_recipient() {
    let (p, plan) =
        story::compile_with_plan(include_str!("../../../examples/keyring.json"), |_| {
            panic!("external artwork")
        })
        .unwrap();
    let board: Value = serde_json::from_str(&plan.unwrap().storyboard).unwrap();
    assert!(board.get("objects").is_none());
    assert_eq!(
        p.encode().unwrap(),
        compile(board.clone()).unwrap().encode().unwrap()
    );
    let items: Vec<_> = board["scenes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| {
            s["layers"]
                .as_array()
                .unwrap()
                .iter()
                .find(|l| l["id"] == "object_spare")
                .unwrap()
        })
        .collect();
    assert!(items.iter().all(|l| l["asset"] == "brass"));
    assert_eq!(items[1]["heldBy"], "visitor1");
    assert_eq!(items[1]["passTo"], "visitor2");
    assert_eq!(items[2]["heldBy"], "visitor2");
    assert_eq!(items[3]["heldBy"], "visitor1");
    assert_eq!(items[4]["exchange"], "put");
    assert_eq!(items[4]["center"], items[5]["center"]);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("handoff.aiv");
    std::fs::write(&path, p.encode().unwrap()).unwrap();
    let q = open(&path).unwrap();
    for at in [12.5, 4., 3.2, 7., 5., 0.] {
        let frame = |p: &Project| render(&p.movie, &p.assets, at * 48000., [320, 180]).unwrap();
        assert_eq!(frame(&p).data(), frame(&q).data());
    }
    compile(serde_json::from_str(include_str!("../../../examples/quick-pass.json")).unwrap())
        .unwrap();
}

#[test]
fn passes_require_free_hands_and_reachable_neighbors() {
    let scene = "Scene cafe\nPlace chair west at 41%\nPlace chair east at 59%\nMira walks to west\nKai walks to east\nMira carries gem";
    let pass = "Continue for 2s\nMira passes gem to Kai";
    let art = json!([{"id":"gem","svg":"<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 80 64'><circle cx='40' cy='32' r='30' fill='#FFCC00'/></svg>"}]);
    let story = |script: String| json!({"title":"Pass","art":art,"directions":script});
    compile(story(format!(
        "{scene}\n{pass}\nContinue\nKai passes gem to Mira"
    )))
    .unwrap();
    for bad in [
        "Mira passes gem to Kai",
        "Continue\nMira passes gem to Mira",
        "Continue\nKai passes gem to Mira",
        "Kai carries cup\nContinue\nMira passes gem to Kai",
        "Continue\nMira passes gem to Jo",
        "Continue\nMira passes gem to Kai\nKai passes gem to Mira",
    ] {
        assert!(compile(story(format!("{scene}\n{bad}"))).is_err(), "{bad}");
    }
    assert!(compile(story(format!("{scene}\n{pass}").replace("41%", "25%"))).is_err());
    let mut unknown = story(scene.into());
    unknown["objects"] = json!({"gem":"absent"});
    assert!(compile(unknown).is_err());
    let mut unsafe_art = story(scene.into());
    unsafe_art["art"][0]["svg"] = json!("<svg xmlns='http://www.w3.org/2000/svg'><script/></svg>");
    assert!(compile(unsafe_art).is_err());
}

#[test]
fn indoor_state_survives_expansion_and_random_access() {
    let (p, plan) = story::compile_with_plan(
        include_str!("../../../examples/nightshift.json"),
        |_| panic!(),
    )
    .unwrap();
    let board: Value = serde_json::from_str(&plan.unwrap().storyboard).unwrap();
    assert_eq!(
        p.encode().unwrap(),
        compile(board.clone()).unwrap().encode().unwrap()
    );
    let s = &board["scenes"];
    assert_eq!(s[0]["layers"][0]["prop"], "lockeddoor");
    assert_eq!(s[1]["layers"][0]["changeFrom"], "lockeddoor");
    assert_eq!(s[3]["lightsOff"], true);
    assert!(s[4].get("lightsOff").is_none());
    assert!(p.source.contains("Object roomDim rect"));
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("night.aiv");
    std::fs::write(&path, p.encode().unwrap()).unwrap();
    let q = open(&path).unwrap();
    for at in [11.5, 4., 3.2, 7., 5., 0., 10.] {
        let frame = |p: &Project| render(&p.movie, &p.assets, at * 48000., [320, 180]).unwrap();
        assert_eq!(frame(&p).data(), frame(&q).data());
    }
}

#[test]
fn consumed_items_and_independent_open_copies() {
    let expand = |input: &str| {
        let (_, plan) = story::compile_with_plan(input, |_| panic!()).unwrap();
        serde_json::from_str::<Value>(&plan.unwrap().storyboard).unwrap()
    };
    let board = expand(include_str!("../../../examples/quick-state.json"));
    let items = board["scenes"][2]["layers"].as_array().unwrap();
    assert!(!items.iter().any(|v| v["id"] == "object_apple"));
    assert!(items.iter().any(|v| v["prop"] == "emptycup"));
    assert!(
        items
            .iter()
            .any(|v| v["prop"] == "box" && v["changeFrom"] == "openbox")
    );
    let script = "Scene cafe\nLights off\nPlace table desk at 12%\nPlace chair a at 41%\nPlace chair b at 59%\nPlace atlas on desk\nAna walks to a\nJay walks to b\nAna carries novel\nContinue\nAna opens novel\nContinue\nAna passes novel to Jay\nContinue";
    let b = expand(
        &json!({"title":"Reading","directions":script,"objects":{"atlas":"book","novel":"book"}})
            .to_string(),
    );
    let last = &b["scenes"][3];
    assert_eq!(last["lightsOff"], true);
    let items = last["layers"].as_array().unwrap();
    assert!(
        items
            .iter()
            .any(|v| v["prop"] == "openbook" && v["heldBy"] == "visitor2")
    );
    assert!(
        items
            .iter()
            .any(|v| v["id"] == "object_atlas" && v["prop"] == "book")
    );
}

#[test]
fn invalid_state_changes_fail() {
    for cue in [
        "Lock hall with key\nJay exits via hall",
        "Lock hall with key\nJay walks to hall\nJay carries spare\nContinue\nJay unlocks hall with spare",
        "Jay walks to hall\nJay carries book\nContinue\nJay closes book",
        "Jay walks to hall\nJay carries apple\nContinue\nJay eats apple\nContinue\nJay eats apple",
        "Jay walks to hall\nJay carries cup\nContinue\nJay drinks cup\nContinue\nJay drinks cup",
        "Jay walks to hall\nJay carries book\nContinue\nJay eats book",
        "Lock missing with key",
        "Lights off\nLights on",
    ] {
        assert!(compile(json!({"title":"Invalid","objects":{"spare":"key"},"directions":format!("Scene library\nPlace door hall at 80%\n{cue}")})).is_err(),"{cue}");
    }
}

#[test]
fn device_triggers_crossfade_and_seek_offline() {
    let (p, plan) =
        story::compile_with_plan(include_str!("../../../examples/firefly.json"), |_| {
            panic!("external asset")
        })
        .unwrap();
    let board: Value = serde_json::from_str(&plan.unwrap().storyboard).unwrap();
    assert_eq!(
        p.encode().unwrap(),
        compile(board.clone()).unwrap().encode().unwrap()
    );
    for (i, s) in board["scenes"].as_array().unwrap().iter().enumerate() {
        let dark = i % 2 == 0;
        assert_eq!(s["lightsOff"], dark);
        assert_eq!(s["weather"], if dark { "rain" } else { "clear" });
        for (id, a, b) in [
            ("object_remote", "idle", "active"),
            ("object_beacon", "asleep", "glowing"),
        ] {
            let layer = s["layers"]
                .as_array()
                .unwrap()
                .iter()
                .find(|l| l["id"] == id)
                .unwrap();
            assert_eq!(layer["asset"], if dark { a } else { b });
            if i > 0 {
                assert_eq!(layer["crossfadeFrom"], if dark { b } else { a });
            }
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("devices.aiv");
    std::fs::write(&path, p.encode().unwrap()).unwrap();
    let q = open(&path).unwrap();
    for at in [8.8, 3.24, 5.1, 7., 4., 0.] {
        let frame = |p: &Project| render(&p.movie, &p.assets, at * 48000., [320, 180]).unwrap();
        assert_eq!(frame(&p).data(), frame(&q).data());
    }
}

#[test]
fn independent_devices_retain_modes_after_a_pass() {
    let mut input: Value =
        serde_json::from_str(include_str!("../../../examples/quick-switch.json")).unwrap();
    let (_, plan) = story::compile_with_plan(&input.to_string(), |_| panic!()).unwrap();
    let board: Value = serde_json::from_str(&plan.unwrap().storyboard).unwrap();
    let layers = board["scenes"][1]["layers"].as_array().unwrap();
    assert!(layers.iter().any(|l| l["id"] == "object_second"
        && l["asset"] == "red"
        && l.get("crossfadeFrom").is_none()));
    assert!(
        layers
            .iter()
            .any(|l| l["id"] == "object_first" && l["asset"] == "green")
    );
    input["directions"] = json!(
        "Scene cafe\nPlace chair west at 41%\nPlace chair east at 59%\nMira walks to west\nKai walks to east\nMira carries first\nContinue\nMira presses first\nContinue\nMira passes first to Kai\nContinue\nKai presses first"
    );
    let (_, plan) = story::compile_with_plan(&input.to_string(), |_| panic!()).unwrap();
    let board: Value = serde_json::from_str(&plan.unwrap().storyboard).unwrap();
    assert!(
        board["scenes"][3]["layers"]
            .as_array()
            .unwrap()
            .iter()
            .any(|l| l["heldBy"] == "visitor1"
                && l["asset"] == "red"
                && l["crossfadeFrom"] == "green")
    );
}

#[test]
fn devices_reject_invalid_states_cycles_and_remote_operators() {
    let input: Value =
        serde_json::from_str(include_str!("../../../examples/firefly.json")).unwrap();
    for field in [
        "initial", "cycle", "art", "target", "operator", "multiple", "weather", "missing", "repeat",
    ] {
        let mut bad = input.clone();
        let script = bad["directions"].as_str().unwrap().to_owned();
        match field {
            "initial" => bad["devices"]["remote"]["initial"] = json!("missing"),
            "cycle" => {
                bad["devices"]["beacon"]["states"]["bright"]["set"] = json!({"remote":"off"})
            }
            "art" => bad["devices"]["remote"]["states"]["on"]["art"] = json!("missing"),
            "target" => {
                bad["devices"]["remote"]["states"]["on"]["set"] = json!({"beacon":"absent"})
            }
            "operator" => bad["directions"] = json!(script.replace("Mira presses", "Kai presses")),
            "multiple" => {
                bad["directions"] = json!(script.replace(
                    "Mira presses remote",
                    "Mira presses remote\nMira presses remote"
                ))
            }
            "weather" => {
                bad["directions"] = json!(
                    script.replace("Mira presses remote", "Weather snow\nMira presses remote")
                )
            }
            "missing" => bad["directions"] = json!(script.replace("Place beacon on desk\n", "")),
            _ => {
                bad["directions"] =
                    json!(script.replace("Mira presses remote", "Mira sets remote to off"))
            }
        }
        assert!(compile(bad).is_err(), "{field}");
    }
}

#[test]
fn timed_chains_round_trip_and_seek_without_replaying_the_press() {
    let (p, plan) =
        story::compile_with_plan(include_str!("../../../examples/cascade.json"), |_| {
            panic!("external asset")
        })
        .unwrap();
    let board: Value = serde_json::from_str(&plan.unwrap().storyboard).unwrap();
    for scene in &board["scenes"].as_array().unwrap()[1..] {
        assert_eq!(scene["audio"][0]["at"], 0.4);
        assert_eq!(scene["audio"][1]["at"], 1.1);
        assert_eq!(scene["lightsAt"], 1.1);
        assert_eq!(scene["weatherAt"], 1.1);
        assert_eq!(scene["reactions"][0]["at"], 1.4);
        assert_eq!(scene["reactions"][0]["actor"], "visitor0");
    }
    let q = compile(board).unwrap();
    assert_eq!(p.encode().unwrap(), q.encode().unwrap());
    for at in [10.5, 7.2, 4.09, 4.11, 3.39, 4.41, 0.] {
        let frame = |p: &Project| render(&p.movie, &p.assets, at * 48000., [320, 180]).unwrap();
        assert_eq!(frame(&p).data(), frame(&q).data());
    }
    let (_, plan) = story::compile_with_plan(
        include_str!("../../../examples/quick-delay.json"),
        |_| panic!(),
    )
    .unwrap();
    let board: Value = serde_json::from_str(&plan.unwrap().storyboard).unwrap();
    assert_eq!(
        board["scenes"][1]["reactions"][0],
        json!({"at":1.0,"name":"happy","actor":"visitor1"})
    );
}

#[test]
fn timed_chains_reject_invalid_or_ambiguous_cues() {
    let input: Value =
        serde_json::from_str(include_str!("../../../examples/cascade.json")).unwrap();
    for (key, value) in [
        ("delay", json!(-1)),
        ("delay", json!(2.5)),
        ("sound", json!("unknown")),
        ("react", json!("bad")),
        ("reactor", json!("absent")),
        ("reactionDelay", json!(1.9)),
    ] {
        let mut bad = input.clone();
        bad["devices"]["beacon"]["states"]["bright"][key] = value;
        assert!(compile(bad).is_err(), "{key}");
    }
    for time in ["0.5", "-1s", "NaNs", "3s"] {
        let mut bad = input.clone();
        bad["recipes"]["pulse"] = json!(format!("At {time} Mira presses remote"));
        assert!(compile(bad).is_err(), "{time}");
    }
    let mut conflict = input;
    let remote = &mut conflict["devices"]["remote"]["states"]["on"];
    remote["react"] = json!("happy");
    remote["reactionDelay"] = json!(1.);
    assert!(compile(conflict).is_err());
}

#[test]
fn camera_recipes_round_trip_and_seek_across_cuts() {
    for source in [
        include_str!("../../../examples/spotlight.json"),
        include_str!("../../../examples/quick-camera.json"),
    ] {
        let (p, plan) = story::compile_with_plan(source, |_| panic!("external media")).unwrap();
        let board: Value = serde_json::from_str(&plan.unwrap().storyboard).unwrap();
        let q = compile(board.clone()).unwrap();
        assert_eq!(p.encode().unwrap(), q.encode().unwrap());
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("shots.aiv");
        std::fs::write(&path, p.encode().unwrap()).unwrap();
        let reopened = open(&path).unwrap();
        let times: &[f64] = if board["scenes"].as_array().unwrap().len() == 1 {
            &[2.61, 1.5, 0., 1.49, 2.59]
        } else {
            assert_eq!(board["scenes"][1]["camera"]["shots"], "auto");
            &[11.6, 4.8, 3.39, 3.4, 4.1, 4.79, 1.5, 0.]
        };
        for &at in times {
            let frame = |p: &Project| render(&p.movie, &p.assets, at * 48000., [320, 180]).unwrap();
            assert_eq!(frame(&p).data(), frame(&reopened).data());
        }
    }
}

#[test]
fn camera_recipes_reject_conflicts_unknown_subjects_and_short_shots() {
    let input: Value =
        serde_json::from_str(include_str!("../../../examples/quick-camera.json")).unwrap();
    for script in [
        "Camera auto",
        "Camera follow Kai",
        "Camera detail missing",
        "Camera wide\nZoom in",
        "Zoom out\nCamera close Mira",
        "Camera wide\nCamera auto",
        "Camera auto\nCamera wide",
        "At 1s Camera close Mira\nAt 0.5s Camera wide",
        "At 0.05s Camera follow Mira",
        "At 3.9s Camera close Mira",
        "At 2s Camera auto",
        "At 2s Camera pan Mira",
    ] {
        let mut bad = input.clone();
        bad["recipes"]["portrait"] = json!(script);
        assert!(compile(bad).is_err(), "{script}");
    }
    let mut bad = scene(json!([]));
    bad["scenes"][0]["camera"] = json!({"shots":[{"view":"wide","at":0}],"zoom":2});
    assert!(compile(bad).is_err());
}

#[test]
fn paired_acting_reuses_roles_and_seeks_across_listener_reactions() {
    let source = include_str!("../../../examples/kindness.json");
    let (p, plan) = story::compile_with_plan(source, |_| panic!("external media")).unwrap();
    let board: Value = serde_json::from_str(&plan.unwrap().storyboard).unwrap();
    for shot in board["scenes"].as_array().unwrap() {
        assert_eq!(shot["performances"][0]["actor"], "Mira");
        assert_eq!(shot["performances"][1]["partner"], "Mira");
        assert_eq!(shot["performances"][1]["at"], 2.2);
    }
    let bytes = p.encode().unwrap();
    assert_eq!(bytes, compile(board.clone()).unwrap().encode().unwrap());
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pair.aiv");
    std::fs::write(&path, bytes).unwrap();
    let q = open(&path).unwrap();
    for at in [10.8, 5.05, 4.99, 1.2, 0., 8.5] {
        let frame = |p: &Project| render(&p.movie, &p.assets, at * 48000., [320, 180]).unwrap();
        assert_eq!(frame(&p).data(), frame(&q).data());
    }
    let mut bad = board;
    bad["scenes"][0]["performances"][1]["partner"] = json!("Absent");
    assert!(compile(bad).is_err());
}

#[test]
fn paired_acting_defaults_and_boundaries() {
    let short = json!({"title":"Turns","recipes":{"talk":"Mira asks Kai\nAt 1.4s Kai answers Mira"},"directions":"Scene forest\nUse talk\nScene harbor\nUse talk"});
    let (_, plan) = story::compile_with_plan(&short.to_string(), |_| panic!()).unwrap();
    let board: Value = serde_json::from_str(&plan.unwrap().storyboard).unwrap();
    for shot in board["scenes"].as_array().unwrap() {
        assert_eq!(shot["duration"], 3.);
    }
    for script in [
        "Mira asks Mira",
        "Mira asks Kai\nAt 1.399s Kai thanks Mira",
        "Mira asks Kai\nAt 2s Kai surprises Bo",
        "Mira asks Kai\nMira waves",
        "At 2.601s Mira asks Kai",
        "At 2s Kai thanks Mira\nAt 0.5s Mira asks Kai",
        "At 1s Mira ignores Kai",
    ] {
        assert!(
            compile(
                json!({"title":"Invalid","directions":format!("Scene forest for 4s\n{script}")})
            )
            .is_err(),
            "{script}"
        );
    }
}

#[test]
fn paired_dialogue_times_recordings_and_preserves_listener_faces() {
    let load = |name: &str| {
        Ok(match name {
            "gift" => include_bytes!("../../../examples/gift.wav").to_vec(),
            "thanks" => include_bytes!("../../../examples/thanks.wav").to_vec(),
            _ => panic!("unexpected asset {name}"),
        })
    };
    let (p, plan) =
        story::compile_with_plan(include_str!("../../../examples/starlight.json"), load).unwrap();
    let plan = plan.unwrap();
    let mut board: Value = serde_json::from_str(&plan.storyboard).unwrap();
    let scene = &board["scenes"][0];
    assert_eq!(scene["duration"], 6.5);
    assert_eq!(scene["performances"][1]["voice"], "thanks");
    for id in ["subject0", "subject1"] {
        for part in ["sound", "lips", "rest"] {
            assert!(
                p.source.contains(&format!("Object {id}__face__{part}")),
                "{id} {part}"
            );
        }
    }
    assert_eq!(
        p.encode().unwrap(),
        story::compile(&plan.storyboard, load)
            .unwrap()
            .encode()
            .unwrap()
    );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("talk.aiv");
    std::fs::write(&file, p.encode().unwrap()).unwrap();
    let q = open(&file).unwrap();
    for t in [5.55, 0.41, 3.225, 3., 1.2, 6.35] {
        let frame = |p: &Project| render(&p.movie, &p.assets, t * 48000., [320, 180]).unwrap();
        assert_eq!(frame(&p).data(), frame(&q).data());
    }
    board["scenes"][0]["captions"] = json!(false);
    let hidden = story::compile(&board.to_string(), load).unwrap();
    assert!(!hidden.source.contains("Object caption1 "));
    assert!(hidden.source.contains("subject1__face__sound"));
}

#[test]
fn paired_dialogue_accepts_text_without_assets_and_rejects_invalid_timing() {
    let short = include_str!("../../../examples/quick-talk.json");
    let p = story::compile(short, |_| panic!("unexpected asset")).unwrap();
    assert!(p.source.contains("Object caption2 text"));
    assert!(p.source.contains("subject0__face__sound"));
    for script in [
        "Scene forest\nMira asks Kai:",
        "Scene forest\nMira asks Kai Ready?",
        "Scene forest for 2s\nMira asks Kai: How much longer do you need?",
        "Scene forest\nMira asks Kai: How much longer do you need?\nAt 1.5s Kai answers Mira: A day.",
    ] {
        assert!(
            compile(json!({"title":"Invalid","directions":script})).is_err(),
            "{script}"
        );
    }
    let mut bad: Value = serde_json::from_str(short).unwrap();
    bad["voices"] = json!({"Nobody":["missing"]});
    assert!(compile(bad.clone()).is_err());
    bad["voices"] = json!({"Mira":["missing"]});
    assert!(story::compile(&bad.to_string(), |_| anyhow::bail!("missing")).is_err());
}

#[test]
fn group_dialogue_stages_named_speakers_and_reopens_at_each_turn() {
    let (p, plan) =
        story::compile_with_plan(include_str!("../../../examples/quick-circle.json"), |_| {
            panic!("external media")
        })
        .unwrap();
    let mut board: Value = serde_json::from_str(&plan.unwrap().storyboard).unwrap();
    assert_eq!(
        board["scenes"][0]["actingGroup"],
        json!(["Mira", "Kai", "Jo"])
    );
    for label in [
        "Mira: See that light?",
        "Jo: A ship!",
        "Kai: They found us.",
    ] {
        assert!(p.source.contains(label), "{label}");
    }
    for i in 0..3 {
        assert!(p.source.contains(&format!("subject{i}__face__sound")));
    }
    let bytes = p.encode().unwrap();
    assert_eq!(bytes, compile(board.clone()).unwrap().encode().unwrap());
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("circle.aiv");
    std::fs::write(&path, bytes).unwrap();
    let q = open(&path).unwrap();
    for at in [4.1, 1.8, 0., 3.2, 1.1] {
        let frame = |p: &Project| render(&p.movie, &p.assets, at * 48000., [320, 180]).unwrap();
        assert_eq!(frame(&p).data(), frame(&q).data());
    }
    board["scenes"][0]["actingGroup"] = json!(["Mira", "Jo", "Absent"]);
    assert!(compile(board).is_err());
}

#[test]
fn group_recipes_allow_ten_turns_and_validate_roster_and_timing() {
    let mut cues = vec![];
    for i in 0..10 {
        let who = ["Ana", "Bo", "Cy", "Dee"][i % 4];
        cues.push(format!("{who} asks everyone: Ready?"));
    }
    let group = |turns: &[String]| json!({"title":"Team","recipes":{"round":turns.join("\n")},"directions":"Scene forest\nGroup Ana Bo Cy Dee\nUse round\nCamera auto"});
    compile(group(&cues)).unwrap();
    cues.push("Bo asks Ana: Go?".into());
    assert!(compile(group(&cues)).is_err());
    for script in [
        "Group Ana Bo\nAna asks Bo: Go?",
        "Group Ana Bo Cy Cy\nAna asks Bo: Go?",
        "Group Ana Bo Cy Dee Eli\nAna asks Bo: Go?",
        "Group Ana everyone Cy\nAna asks Cy: Go?",
        "Group Ana Bo Cy",
        "Group Ana Bo Cy\nAna asks Max: Go?",
        "Group Ana Bo Cy\nMax asks everyone: Go?",
        "Group Ana Bo Cy\nAna asks Ana: Go?",
        "Group Ana Bo Cy\nAna asks Bo: Go?\nAt 0.2s Cy thanks everyone",
        "Group Ana Bo Cy\nAna asks Bo: Go?\nDee waves",
    ] {
        assert!(
            compile(json!({"title":"Bad","directions":format!("Scene forest\n{script}")})).is_err(),
            "{script}"
        );
    }
}

#[test]
fn walking_dialogue_keeps_the_recorded_clock_when_seeking() {
    let load = |id: &str| {
        Ok(match id {
            "gift" => include_bytes!("../../../examples/gift.wav").to_vec(),
            "thanks" => include_bytes!("../../../examples/thanks.wav").to_vec(),
            _ => panic!("unexpected asset {id}"),
        })
    };
    let (p, plan) =
        story::compile_with_plan(include_str!("../../../examples/promenade.json"), load).unwrap();
    let plan = plan.unwrap();
    let board: Value = serde_json::from_str(&plan.storyboard).unwrap();
    assert_eq!(board["scenes"][0]["blocking"][2]["value"], "close");
    let bytes = p.encode().unwrap();
    assert_eq!(
        bytes,
        story::compile(&plan.storyboard, load)
            .unwrap()
            .encode()
            .unwrap()
    );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("walk.aiv");
    std::fs::write(&file, bytes).unwrap();
    let q = open(&file).unwrap();
    for at in [9.8, 6.6, 3.4, 0., 1.6, 4.415, 7.65, 8.] {
        let frame = |p: &Project| render(&p.movie, &p.assets, at * 48000., [320, 180]).unwrap();
        assert_eq!(frame(&p).data(), frame(&q).data());
    }
}

#[test]
fn paired_walk_supports_return_and_rejects_conflicting_routes() {
    let input: Value =
        serde_json::from_str(include_str!("../../../examples/quick-walk.json")).unwrap();
    let p = compile(input).unwrap();
    assert!(p.source.contains("Move subject1Shadow"));
    let route = |s: &str| json!({"title":"Walk","directions":format!("Scene city for 10s\nMira asks Kai: Ready?\n{s}\nCamera group")});
    compile(route("Walk left for 3s\nAt 3s Formation close for 1s\nAt 4s Formation wide for 1s\nAt 5s Walk right for 3s")).unwrap();
    for script in [
        "Enter Kai left for 3s",
        "Exit Mira left for 2s",
        "At 1s Enter Mira left for 3s",
        "At 8s Exit Kai right for 3s",
        "Formation wide for 1s",
        "Walk down for 3s",
        "Walk right for 4s\nAt 3s Formation close for 2s",
        "Walk right for 0.4s",
        "Walk right for 2s\nAt 2s Walk right for 3s",
        "At 4s Exit Kim right for 4s",
        "At 2s Exit Kai right for 3s\nAt 5s Walk right for 3s",
    ] {
        assert!(compile(route(script)).is_err(), "{script}");
    }
    assert!(
        compile(json!({"title":"Invalid","directions":"Scene forest\nWalk right for 3s"})).is_err()
    );
}

#[test]
fn crossing_and_approaching_keep_routes_on_reopen() {
    let load = |id: &str| {
        Ok(match id {
            "gift" => include_bytes!("../../../examples/gift.wav").to_vec(),
            "thanks" => include_bytes!("../../../examples/thanks.wav").to_vec(),
            _ => panic!("unexpected asset {id}"),
        })
    };
    let (p, plan) =
        story::compile_with_plan(include_str!("../../../examples/crosswind.json"), load).unwrap();
    let bytes = p.encode().unwrap();
    assert_eq!(
        bytes,
        story::compile(&plan.unwrap().storyboard, load)
            .unwrap()
            .encode()
            .unwrap()
    );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("crosswind.aiv");
    std::fs::write(&file, bytes).unwrap();
    let q = open(&file).unwrap();
    for at in [9.9, 1.5, 0., 3., 4.5, 7., 1.75] {
        let frame = |p: &Project| render(&p.movie, &p.assets, at * 48000., [320, 180]).unwrap();
        assert_eq!(frame(&p).data(), frame(&q).data());
    }
}

#[test]
fn individual_routes_respect_neighbors_and_final_order() {
    compile(serde_json::from_str(include_str!("../../../examples/quick-approach.json")).unwrap())
        .unwrap();
    let route = |s: &str| json!({"title":"Route","directions":format!("Scene city for 10s\nGroup Mira Kai Jo\nMira asks Kai: Ready?\n{s}\nCamera auto")});
    compile(route(
        "Kai crosses Mira for 3s\nAt 3s Mira moves to 55% for 2s\nAt 7s Kai departs left for 3s",
    ))
    .unwrap();
    for s in [
        "Kai crosses Kai for 2s",
        "Mira crosses Jo for 4s",
        "Sam approaches Mira for 2s",
        "Mira moves to 50% for 3s",
        "Mira moves to 70% for 4s",
        "Jo moves to 96% for 2s",
        "Kai approaches gift for 2s",
        "Prop box at 90%\nProp box at 85%",
        "Kai crosses Jo for 3s\nAt 2s Mira approaches Jo for 2s",
        "Kai crosses Jo for 3s\nAt 7s Jo departs right for 3s",
        "Kai crosses Jo for 3s\nAt 3s Formation close for 2s",
    ] {
        assert!(compile(route(s)).is_err(), "{s}");
    }
}
#[test]
fn concurrent_routes_reopen_at_arbitrary_frames() {
    let load = |id: &str| {
        Ok(match id {
            "gift" => include_bytes!("../../../examples/gift.wav").to_vec(),
            "thanks" => include_bytes!("../../../examples/thanks.wav").to_vec(),
            _ => panic!("unexpected asset {id}"),
        })
    };
    let (p, plan) =
        story::compile_with_plan(include_str!("../../../examples/slipstream.json"), load).unwrap();
    let bytes = p.encode().unwrap();
    assert_eq!(
        bytes,
        story::compile(&plan.unwrap().storyboard, load)
            .unwrap()
            .encode()
            .unwrap()
    );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("slipstream.aiv");
    std::fs::write(&file, bytes).unwrap();
    let q = open(&file).unwrap();
    for at in [9.9, 1.5, 0., 3., 4.5, 7., 1.75] {
        let frame = |p: &Project| render(&p.movie, &p.assets, at * 48000., [320, 180]).unwrap();
        assert_eq!(frame(&p).data(), frame(&q).data());
    }
}

#[test]
fn synchronized_routes_validate_occupancy_and_leader_chains() {
    compile(serde_json::from_str(include_str!("../../../examples/quick-run.json")).unwrap())
        .unwrap();
    let route = |s: &str| json!({"title":"Run","directions":format!("Scene city for 8s\nGroup Mira Kai Jo\nMira asks Kai: Ready?\n{s}\nCamera auto")});
    let a = compile(route(
        "Mira follows Kai for 2s\nKai follows Jo for 2s\nJo runs to 88% for 2s",
    ))
    .unwrap();
    let b = compile(route(
        "Jo runs to 88% for 2s\nKai follows Jo for 2s\nMira follows Kai for 2s",
    ))
    .unwrap();
    assert_eq!(a.source, b.source);
    compile(route("Mira moves to 90% for 4s")).unwrap();
    compile(json!({"title":"Four","directions":"Scene forest for 6s\nGroup A B C D\nA asks everyone: Go?\nA follows B for 2s\nB follows C for 2s\nC follows D for 2s\nD runs to 88% for 2s"})).unwrap();
    for s in [
        "Mira follows Kai for 2s",
        "Mira follows Kai for 2s\nKai follows Mira for 2s",
        "Mira moves to 12% for 2s\nKai follows Mira for 2s\nJo stops for 1s",
        "Mira runs to 88% for 1s\nMira stops for 1s",
        "Kai moves to 60% for 3s\nAt 1s Mira runs to 20% for 2s",
        "Mira curves to 40% for 3s\nKai runs to 40% for 3s",
        "Prop box at 90%\nJo moves to 90% for 2s",
        "Mira follows Jo for 2s\nJo moves to 58% for 2s",
        "Mira stops for 0.2s",
    ] {
        assert!(compile(route(s)).is_err(), "{s}");
    }
}
