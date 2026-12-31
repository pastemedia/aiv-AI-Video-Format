use super::*;
mod harbor;
mod interior;
use illustration::Palette;
use std::f64::consts::TAU;

struct Random(u32);
impl Random {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(1664525).wrapping_add(1013904223);
        f64::from(self.0) / 4294967296.
    }
}
fn shape(kind: &str, center: [f64; 2], size: [f64; 2], color: &str) -> Layer {
    Layer {
        kind: kind.into(),
        center: Some(center),
        size: Some(size),
        color: Some(color.into()),
        ..Default::default()
    }
}
fn dot(x: f64, y: f64, r: f64, color: &str) -> Layer {
    Layer {
        kind: "circle".into(),
        radius: Some(r),
        center: Some([x, y]),
        color: Some(color.into()),
        ..Default::default()
    }
}

fn landscape(
    e: &Environment,
    [w, h]: [f64; 2],
    camera: bool,
    out: &mut Vec<Layer>,
    palette: Option<Palette>,
    artwork: &mut rig::human::Artwork,
) {
    let mut rng = Random(e.seed);
    let [sky, horizon, sun, far, near, ground] = if let Some(p) = palette {
        let [ink, paper, accent, water] = p.colors();
        match e.time {
            Time::Day => [water, paper, paper, water, ink, water],
            Time::Sunset => [accent, paper, paper, accent, water, ink],
            Time::Night => [ink, water, paper, water, ink, ink],
        }
    } else {
        match e.time {
            Time::Day => [
                "#73C9E1", "#FFF0C5", "#FFF8CC", "#76ACAB", "#296E73", "#164655",
            ],
            Time::Sunset => [
                "#70528D", "#FFBC76", "#FFE8AD", "#AA596B", "#633B63", "#282742",
            ],
            Time::Night => [
                "#101637", "#48689D", "#DEEDFA", "#354472", "#222E56", "#111932",
            ],
        }
    };
    let mut bg = shape("rect", [w / 2., h / 2.], [w, h], sky);
    bg.gradient = Some(horizon.into());
    bg.fixed = true;
    out.push(bg);
    let sun_x = if matches!(e.landscape, Landscape::Harbor) {
        0.59
    } else {
        0.74
    };
    let mut orb = dot(w * sun_x, h * 0.29, 0.126 * h.min(w), sun);
    orb.fixed = true;
    out.push(orb);
    if matches!(e.time, Time::Night) {
        for _ in 0..26 {
            let mut star = dot(
                w * rng.next(),
                h * 0.48 * rng.next(),
                0.6 + rng.next() * 1.7,
                sun,
            );
            star.fixed = true;
            out.push(star);
        }
    }
    if matches!(e.landscape, Landscape::Street) {
        street(e, [w, h], camera, out, far);
    } else if matches!(e.landscape, Landscape::Harbor) {
        harbor::draw(
            [w, h],
            camera,
            palette.unwrap_or(Palette::Coastal),
            e,
            out,
            artwork,
        );
    } else {
        for (i, color) in [far, near].into_iter().enumerate() {
            let count = match e.landscape {
                Landscape::Harbor
                | Landscape::Street
                | Landscape::Library
                | Landscape::Cafe
                | Landscape::Classroom
                | Landscape::Lounge => unreachable!(),
                Landscape::City => 20,
                Landscape::Mountains => 7,
                Landscape::Forest => {
                    if i == 0 {
                        8
                    } else {
                        24
                    }
                }
            };
            let dx = w / count as f64;
            for j in -3..count + 3 {
                let x = (j as f64 + 0.5) * dx;
                let top = h * (0.27 + 0.18 * i as f64 + 0.26 * rng.next());
                let base = h * 0.88;
                let mut add = |mut l: Layer| {
                    l.parallax = camera.then_some(0.16 + 0.18 * i as f64);
                    out.push(l);
                };
                if matches!(e.landscape, Landscape::City) {
                    add(shape(
                        "rect",
                        [x, (base + top) / 2.],
                        [dx + 1., base - top],
                        color,
                    ));
                    if rng.next() > 0.3 {
                        let mut windows =
                            shape("rect", [x, top + h * 0.034], [dx * 0.52, h * 0.009], sun);
                        windows.count = Some(3);
                        windows.step = Some([0., h * 0.021]);
                        windows.opacity = Some(0.64);
                        add(windows);
                    }
                } else if matches!(e.landscape, Landscape::Forest) && i == 1 {
                    add(shape(
                        "triangle",
                        [x, (top + base) / 2.],
                        [dx * 2.4, base - top],
                        color,
                    ));
                    add(shape(
                        "triangle",
                        [x, top + (base - top) * 0.24],
                        [dx * 1.6, (base - top) * 0.62],
                        color,
                    ));
                } else {
                    add(shape(
                        "triangle",
                        [x, (base + top) / 2.],
                        [dx * 3.6, base - top],
                        color,
                    ));
                    if i == 0 {
                        let mut cap = shape(
                            "triangle",
                            [x, top + (base - top) * 0.09],
                            [dx * 0.648, (base - top) * 0.18],
                            sun,
                        );
                        cap.opacity = Some(0.67);
                        add(cap);
                    }
                }
            }
        }
        let mut floor = shape("rect", [w * 0.5, h * 1.175], [w * 2., h], ground);
        floor.gradient = Some(near.into());
        floor.parallax = camera.then_some(0.45);
        out.push(floor);
    }
    if let Some(id) = &e.component {
        out.push(Layer {
            kind: "component".into(),
            component: Some(id.clone()),
            center: Some([w / 2., h / 2.]),
            ..Default::default()
        });
    }
}

// Sample periodic motion on a global grid so a cut never restarts the motion.
// Insert adjacent samples at wrap boundaries to keep drops from travelling upwards.
fn cycle(
    l: &mut Layer,
    (clock, len): (u64, u64),
    period: u64,
    phase: u64,
    steps: u64,
    wrap: bool,
    point: impl Fn(f64) -> [f64; 2],
) -> Result<()> {
    let start = clock + phase;
    let end = start + len;
    let mut times = BTreeSet::from([end]);
    let stride = period / steps;
    let mut tick = (start / stride + 1) * stride;
    while tick <= end {
        if wrap && tick.is_multiple_of(period) && tick > start + 1 {
            times.insert(tick - 1);
        }
        times.insert(tick);
        ensure!(
            times.len() <= 128,
            "split long weather or crowd shots into shorter scenes"
        );
        tick += stride;
    }
    let sample = |t| point((t % period) as f64 / period as f64);
    l.center = Some(sample(start));
    for t in times {
        l.keys.push(Key {
            center: Some(sample(t)),
            at: (t - start) as f64 / 1000.,
            ease: Some("linear".into()),
            ..Default::default()
        });
    }
    Ok(())
}

pub(super) fn build(
    s: &mut Scene,
    env: Option<&Environment>,
    size: [f64; 2],
    clock: u64,
    len: u64,
    palette: Option<Palette>,
    artwork: &mut rig::human::Artwork,
) -> Result<()> {
    let [w, h] = size;
    let seed = env.map_or(0, |e| e.seed);
    let weather = s
        .weather
        .or(env.and_then(|e| e.weather))
        .unwrap_or(Weather::Clear);
    let wind = s.wind.or(env.and_then(|e| e.wind)).unwrap_or(0.16);
    for l in &mut s.layers {
        if l.cloth {
            l.breeze = wind;
        }
    }
    let crowd = s.crowd.or(env.and_then(|e| e.crowd)).unwrap_or(0);
    let mut layers = Vec::new();
    let indoors = env.is_some_and(|e| e.landscape.indoor());
    if let Some(e) = env.filter(|e| e.landscape.indoor()) {
        interior::build(s, e, size, palette, artwork, &mut layers)?;
    } else if let Some(e) = env {
        landscape(
            e,
            size,
            s.camera.is_some() || s.lens.is_some(),
            &mut layers,
            palette,
            artwork,
        );
    }
    for (i, l) in layers.iter_mut().enumerate() {
        if !indoors {
            l.id = Some(format!("scenery{i}"));
            l.depth = -1000;
        }
        if s.lens.is_some()
            && let Some(f) = l.parallax.take()
        {
            // Preserve the original composition at the start of the move.
            let distance = 1. / f;
            l.z = Some(distance - 1.);
            l.scale = Some(distance * l.scale.unwrap_or(1.));
            if let Some(step) = l.step {
                l.step = Some(step.map(|v| v * distance));
            }
            if let Some([x, y]) = l.center {
                l.center = Some([
                    w / 2. + (x - w / 2.) * distance,
                    h / 2. + (y - h / 2.) * distance,
                ]);
            }
            l.depth += i as i32;
        }
    }
    let mut rng = Random(seed ^ 0x5e428e9);
    for i in 0..crowd {
        let x = w * (i as f64 + 0.35 + rng.next() * 0.3) / crowd as f64;
        let height = (h * (0.135 + rng.next() * 0.045)).min(w * 1.6 / crowd as f64);
        let y = h * (0.70 + 0.045 * rng.next());
        let color = ["#F5AB68", "#8ACFC4", "#B086A6", "#F67563"][(rng.next() * 4.) as usize];
        let id = format!("crowd{i}");
        let mut group = Layer {
            kind: "group".into(),
            id: Some(id.clone()),
            depth: -500,
            ..Default::default()
        };
        cycle(
            &mut group,
            (clock, len),
            1600,
            (rng.next() * 1600.) as u64,
            4,
            false,
            |t| {
                [
                    x + height * 0.055 * (TAU * t).sin(),
                    y - height * (0.49 + 0.045 * (TAU * t).cos()),
                ]
            },
        )?;
        layers.push(group);
        let dark = "#292544";
        let unit = |x: f64, y: f64| [x * height, y * height];
        for (part, mut child) in [
            shape("pill", unit(-0.096, 0.34), unit(0.12, 0.33), dark),
            shape("pill", unit(0.096, 0.34), unit(0.12, 0.33), dark),
            shape("pill", unit(0., 0.04), unit(0.46, 0.53), color),
            dot(0., -height * 0.29, height * 0.21, "#2B203C"),
            shape("pill", unit(0., -0.26), unit(0.35, 0.26), "#FFE3B9"),
            dot(-0.07 * height, -0.26 * height, 0.032 * height, dark),
            dot(0.07 * height, -0.26 * height, 0.032 * height, dark),
            shape("pill", unit(0., -0.055), unit(0.4, 0.055), "#FFE3B9"),
        ]
        .into_iter()
        .enumerate()
        {
            child.id = Some(format!("{id}part{part}"));
            child.parent = Some(id.clone());
            child.depth = -500;
            layers.push(child);
        }
    }
    if let Some(t) = s.lights_at {
        ensure!(
            indoors && (1..len).contains(&ms(t)?),
            "lightsAt requires a time inside an indoor scene"
        );
    }
    ensure!(
        s.weather_at.is_some() == s.weather_from.is_some(),
        "use weatherAt with weatherFrom"
    );
    let at = ms(s.weather_at.unwrap_or_default())?;
    ensure!(
        s.weather_at.is_none() || ((1..len).contains(&at) && s.weather.is_some()),
        "weatherAt requires weather and a time inside the scene"
    );
    for (weather, offset, duration, prior) in [
        (weather, at, len - at, false),
        (s.weather_from.unwrap_or(Weather::Clear), 0, at, true),
    ] {
        if matches!(weather, Weather::Clear) {
            continue;
        }
        let mut rng = Random(seed ^ 0xa370524);
        let rain = matches!(weather, Weather::Rain);
        for i in 0..48 {
            let z = rng.next();
            let x = w * (rng.next() * 1.4 - 0.2);
            let mut p = if rain {
                let mut drop = shape(
                    "pill",
                    [0.; 2],
                    [1. + z, h * (0.017 + 0.025 * z)],
                    "#C4E6FF",
                );
                drop.rotation = Some(-(wind * 0.4).atan().to_degrees());
                drop
            } else {
                dot(0., 0., 1.5 + 3. * z, "#F5FCFF")
            };
            if prior {
                p.id = Some(format!("priorWeather{i}"));
                p.end = s.weather_at;
            } else {
                p.id = Some(format!("weather{i}"));
                p.start = s.weather_at;
            }
            p.depth = if indoors { -1001 } else { 500 };
            p.fixed = !indoors;
            p.opacity = Some(0.4 + 0.5 * z);
            let period = if rain {
                800 + ((1. - z) * 700.) as u64
            } else {
                (650 + (600. * z) as u64) * 8
            };
            cycle(
                &mut p,
                (clock + offset, duration),
                period,
                (rng.next() * period as f64) as u64,
                if rain { 1 } else { 8 },
                true,
                |t| {
                    let drift = if rain {
                        0.
                    } else {
                        0.037 * h * (TAU * t * 2.).sin()
                    };
                    [x + wind * (t - 0.5) * h * 0.48 + drift, h * (t * 1.2 - 0.1)]
                },
            )?;
            layers.push(p);
        }
    }
    s.layers.extend(layers);
    Ok(())
}

// Use a separate stream so switching on the stars never rearranges the street.
fn street(e: &Environment, [w, h]: [f64; 2], camera: bool, out: &mut Vec<Layer>, far: &str) {
    use props::Kind::*;
    let mut rng = Random(e.seed);
    let night = matches!(e.time, Time::Night);
    let mut plane = |mut l: Layer, f| {
        l.parallax = camera.then_some(f);
        out.push(l)
    };
    for i in 0..24 {
        let height = h * (0.24 + 0.37 * rng.next());
        plane(
            shape(
                "rect",
                [w * (i as f64 / 12. - 0.5), h * 0.68 - height / 2.],
                [w / 11., height],
                far,
            ),
            0.18,
        );
    }
    let cols = (w / (h * 0.32)).ceil().clamp(3., 16.) as i32;
    let dx = w / f64::from(cols);
    for i in -3..cols + 3 {
        let k = match (rng.next() * 4.) as u8 {
            0 => House,
            1 => Tower,
            _ => Shop,
        };
        let floors = Some(1 + (rng.next() * 4.) as u8);
        let [a, b] = k.size(floors);
        let height = b * dx / a;
        plane(
            Layer {
                kind: "prop".into(),
                prop: Some(k),
                style: e.style.clone(),
                lit: Some(night),
                floors,
                center: Some([(f64::from(i) + 0.5) * dx, h * 0.68 - height / 2.]),
                size: Some([dx + 1., height]),
                ..Default::default()
            },
            0.42,
        );
    }
    for (y, height, paint) in [
        (0.68, 0.6, if night { "#232438" } else { "#46516A" }),
        (0.68, 0.09, if night { "#68607A" } else { "#EAC5A0" }),
        (0.76, 0.012, "#B08B83"),
    ] {
        plane(
            shape(
                "rect",
                [w / 2., h * (y + height / 2.)],
                [w * 2., height * h],
                paint,
            ),
            0.42,
        );
    }
    for i in -4..13 {
        plane(
            shape(
                "rect",
                [f64::from(i) * w / 8., 0.94 * h],
                [0.06 * w, 0.009 * h],
                "#FFDF95",
            ),
            0.7,
        );
    }
}
