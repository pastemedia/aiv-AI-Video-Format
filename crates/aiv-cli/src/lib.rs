//! SDL desktop transport. The movie remains embedded and is sampled on demand.
#[cfg(not(feature = "player"))]
pub fn play(_: Option<std::path::PathBuf>, _: bool) -> anyhow::Result<()> {
    anyhow::bail!("unsupported: rebuild with --features player for native playback")
}

#[cfg(feature = "player")]
mod player {
    use aiv_ir::Movie;
    use anyhow::{Context, Result, anyhow};
    use fontdue::Font;
    use sdl2::{
        audio::{AudioQueue, AudioSpecDesired},
        event::Event,
        keyboard::Keycode as Key,
        mouse::MouseButton,
        pixels::PixelFormatEnum,
        video::FullscreenType,
    };
    use std::{
        path::PathBuf,
        time::{Duration, Instant},
    };
    use tiny_skia::{Color, Paint, Pixmap, Rect, Transform};
    fn err(e: impl std::fmt::Display) -> anyhow::Error {
        anyhow!("{e}")
    }

    #[derive(Default)]
    struct Transport {
        tick: u64,
        playing: bool,
        muted: bool,
        looping: bool,
    }
    impl Transport {
        fn frame(&self, m: &Movie) -> u64 {
            (self.tick * m.fps[0] as u64 / (48000 * m.fps[1] as u64)).min(m.frames() - 1)
        }
        fn step(&mut self, m: &Movie, delta: i64) {
            self.playing = false;
            let frame = self
                .frame(m)
                .saturating_add_signed(delta)
                .min(m.frames() - 1);
            self.tick = (m.tick(frame).ceil() as u64).min(m.duration - 1);
        }
        fn toggle(&mut self, duration: u64) {
            if self.tick >= duration {
                self.tick = 0;
            }
            self.playing = !self.playing;
        }
        fn scrub(&mut self, x: i32, duration: u64) {
            self.tick =
                (x.saturating_sub(24).clamp(0, 912) as u64 * duration / 912).min(duration - 1);
        }
    }
    struct Clock {
        device: Option<AudioQueue<i16>>,
        queued: u64,
        anchor: Instant,
        base: u64,
    }
    impl Clock {
        fn reset(&mut self, t: &Transport) {
            if let Some(q) = &self.device {
                q.pause();
                q.clear();
            }
            self.anchor = Instant::now();
            self.base = t.tick;
            self.queued = t.tick;
        }
        fn update(
            &mut self,
            t: &mut Transport,
            m: &Movie,
            waves: &std::collections::BTreeMap<String, aiv_audio::Wave<'_>>,
        ) -> Result<()> {
            if !t.playing {
                return Ok(());
            }
            if let Some(q) = &self.device {
                let left = u64::from(q.size() / 4);
                t.tick = self.queued.saturating_sub(left);
                if left < 4800 && self.queued < m.duration {
                    let n = (m.duration - self.queued).min(4800) as usize;
                    let mut buf = [0; 9600];
                    let samples = &mut buf[..2 * n];
                    if !t.muted {
                        aiv_audio::mix_into(m, waves, self.queued, samples);
                    }
                    q.queue_audio(samples).map_err(err)?;
                    self.queued += n as u64;
                    q.resume();
                }
            } else {
                t.tick = (self.base + (self.anchor.elapsed().as_secs_f64() * 48000.) as u64)
                    .min(m.duration);
            }
            Ok(())
        }
    }
    const W: u32 = 960;
    const H: u32 = 628;
    const WHITE: u32 = 0xe9eef6;
    const MINT: u32 = 0x61dfc2;
    const DIM: u32 = 0xa4b4ca;
    fn rgb(c: u32) -> [u8; 3] {
        [(c >> 16) as u8, (c >> 8) as u8, c as u8]
    }
    fn bar(p: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, c: u32) {
        let [r, g, b] = rgb(c);
        let mut brush = Paint::default();
        brush.set_color_rgba8(r, g, b, 255);
        if let Some(rect) = Rect::from_xywh(x, y, w, h) {
            p.fill_rect(rect, &brush, Transform::identity(), None);
        }
    }
    fn label(p: &mut Pixmap, font: &Font, x: i32, y: i32, text: &str, size: f32, c: u32) {
        let mut pen = x as f32;
        for ch in text.chars() {
            let (m, mask) = font.rasterize(ch, size);
            for (i, a) in mask.iter().enumerate() {
                if *a == 0 {
                    continue;
                }
                let px = pen.round() as i32 + m.xmin + (i % m.width) as i32;
                let py = y - m.ymin - m.height as i32 + (i / m.width) as i32;
                if (0..W as i32).contains(&px) && (0..H as i32).contains(&py) {
                    let pos = (py as usize * W as usize + px as usize) * 4;
                    for (v, src) in p.data_mut()[pos..pos + 3].iter_mut().zip(rgb(c)) {
                        *v = ((src as u32 * (*a as u32) + *v as u32 * (255 - *a as u32)) / 255)
                            as u8;
                    }
                }
            }
            pen += m.advance_width;
        }
    }
    fn time(t: u64) -> String {
        format!(
            "{:02}:{:02}.{:02}",
            t / 2880000,
            t / 48000 % 60,
            t / 480 % 100
        )
    }
    fn toolbar(p: &mut Pixmap, font: &Font, m: Option<&Movie>, t: &Transport) {
        bar(p, 0., 540., 960., 88., 0x141e30);
        let text = |p: &mut Pixmap, x, s: &str, c| label(p, font, x, 604, s, 15., c);
        text(p, 891, "Open", MINT);
        if let Some(m) = m {
            bar(p, 24., 560., 912., 4., 0x38475e);
            for s in &m.scenes {
                bar(
                    p,
                    24. + 912. * s.start as f32 / m.duration as f32,
                    557.,
                    2.,
                    10.,
                    DIM,
                );
            }
            let fill = 912. * t.tick as f32 / m.duration as f32;
            bar(p, 24., 560., fill, 4., MINT);
            bar(p, 21. + fill, 555., 6., 14., WHITE);
            text(p, 24, if t.playing { "Pause" } else { "Play" }, MINT);
            text(p, 101, "Back", WHITE);
            text(p, 165, "Step", WHITE);
            text(
                p,
                240,
                &format!("{}  /  {}", time(t.tick), time(m.duration)),
                DIM,
            );
            text(p, 500, &format!("Frame {}", t.frame(m) + 1), DIM);
            text(p, 650, "Loop", if t.looping { MINT } else { DIM });
            text(p, 722, if t.muted { "Unmute" } else { "Mute" }, WHITE);
            text(p, 815, "Full", WHITE);
        } else {
            label(p, font, 365, 245, "Omega AIV", 42., WHITE);
            label(
                p,
                font,
                314,
                296,
                "Drop an .aiv file here or press O to open",
                17.,
                MINT,
            );
        }
    }
    pub fn play(mut path: Option<PathBuf>, exit_at_end: bool) -> Result<()> {
        let sdl = sdl2::init().map_err(err)?;
        let video = sdl.video().map_err(err)?;
        let window = video
            .window("Omega AIV", W, H)
            .position_centered()
            .resizable()
            .build()?;
        let mut canvas = window.into_canvas().software().build()?;
        canvas.set_logical_size(W, H).map_err(err)?;
        let creator = canvas.texture_creator();
        let mut texture = creator.create_texture_streaming(PixelFormatEnum::RGBA32, W, H)?;
        let mut events = sdl.event_pump().map_err(err)?;
        let font = Font::from_bytes(
            include_bytes!("../../aiv-assets/fonts/NotoSans-Regular.ttf") as &[u8],
            Default::default(),
        )
        .map_err(err)?;
        let mut pixels = Pixmap::new(W, H).context("player surface")?;
        'load: loop {
            let project = match path.take() {
                Some(p) => match aiv_compiler::open(&p) {
                    Ok(p) => Some(p),
                    Err(e) if exit_at_end => return Err(e),
                    Err(e) => {
                        sdl2::messagebox::show_simple_message_box(
                            sdl2::messagebox::MessageBoxFlag::ERROR,
                            "Cannot open AIV",
                            &format!("{e:#}"),
                            canvas.window(),
                        )
                        .map_err(err)?;
                        None
                    }
                },
                None => None,
            };
            let m = project.as_ref().map(|p| &p.movie);
            let safe_title: String = m
                .map_or("Open a file", |v| v.title.as_str())
                .chars()
                .filter(|c| !c.is_control())
                .take(120)
                .collect();
            canvas
                .window_mut()
                .set_title(&format!("Omega AIV  |  {safe_title}"))?;
            let waves = if let Some(p) = &project {
                aiv_audio::sources(&p.movie, &p.assets)?
            } else {
                Default::default()
            };
            let device = if waves.is_empty() {
                None
            } else {
                match sdl.audio().and_then(|audio| {
                    audio.open_queue::<i16, _>(
                        None,
                        &AudioSpecDesired {
                            freq: Some(48000),
                            channels: Some(2),
                            samples: Some(512),
                        },
                    )
                }) {
                    Ok(queue) => Some(queue),
                    Err(e) => {
                        eprintln!("Audio device unavailable, continuing silently: {e}");
                        None
                    }
                }
            };
            let mut clock = Clock {
                device,
                queued: 0,
                base: 0,
                anchor: Instant::now(),
            };
            let mut state = Transport::default();
            let mut previous = None;
            let mut cache = aiv_render_cpu::Cache::default();
            let mut dirty = true;
            let mut drag = None;
            pixels.fill(Color::from_rgba8(12, 20, 34, 255));
            loop {
                for event in events.poll_iter() {
                    dirty = true;
                    let key = match event {
                        Event::Quit { .. } => return Ok(()),
                        Event::DropFile { filename, .. } => {
                            path = Some(filename.into());
                            continue 'load;
                        }
                        Event::KeyDown {
                            keycode: Some(k), ..
                        } => k,
                        Event::MouseButtonDown {
                            mouse_btn: MouseButton::Left,
                            y,
                            ..
                        } if y < 540 => Key::Space,
                        Event::MouseButtonDown {
                            mouse_btn: MouseButton::Left,
                            x,
                            y,
                            ..
                        } if y < 578 => {
                            if let Some(m) = m {
                                drag = Some(state.playing);
                                state.playing = false;
                                state.scrub(x, m.duration);
                                clock.reset(&state);
                            }
                            continue;
                        }
                        Event::MouseMotion { x, .. } if drag.is_some() => {
                            if let Some(m) = m {
                                state.scrub(x, m.duration);
                                clock.reset(&state);
                            }
                            continue;
                        }
                        Event::MouseButtonUp {
                            mouse_btn: MouseButton::Left,
                            ..
                        } => {
                            if let Some(resume) = drag.take() {
                                state.playing = resume;
                                clock.reset(&state);
                            }
                            continue;
                        }
                        Event::MouseButtonDown {
                            mouse_btn: MouseButton::Left,
                            x,
                            ..
                        } => match x {
                            0..85 => Key::Space,
                            85..150 => Key::Left,
                            150..230 => Key::Right,
                            630..705 => Key::L,
                            705..800 => Key::M,
                            800..870 => Key::F,
                            870.. => Key::O,
                            _ => continue,
                        },
                        _ => continue,
                    };
                    match key {
                        Key::Escape | Key::Q => return Ok(()),
                        Key::O => {
                            if let Some(q) = &clock.device {
                                q.pause();
                            }
                            if let Some(name) = tinyfiledialogs::open_file_dialog(
                                "Open AIV",
                                "",
                                Some((&["*.aiv"], "Omega AIV")),
                            ) {
                                path = Some(name.into());
                                continue 'load;
                            }
                            clock.reset(&state);
                            continue;
                        }
                        Key::F => {
                            let win = canvas.window_mut();
                            let fs = win.fullscreen_state();
                            win.set_fullscreen(if fs == FullscreenType::Off {
                                FullscreenType::Desktop
                            } else {
                                FullscreenType::Off
                            })
                            .map_err(err)?;
                            continue;
                        }
                        _ => {}
                    }
                    let Some(m) = m else { continue };
                    match key {
                        Key::Space => state.toggle(m.duration),
                        Key::Left => state.step(m, -1),
                        Key::Right => state.step(m, 1),
                        Key::Home => state.tick = 0,
                        Key::End => {
                            state.tick = m.duration;
                            state.playing = false
                        }
                        Key::L => state.looping = !state.looping,
                        Key::M => state.muted = !state.muted,
                        _ => continue,
                    }
                    clock.reset(&state);
                }
                if let Some(p) = &project {
                    let movie = &p.movie;
                    clock.update(&mut state, movie, &waves)?;
                    if state.playing && state.tick >= movie.duration {
                        if exit_at_end {
                            return Ok(());
                        }
                        if state.looping {
                            state.tick = 0;
                        } else {
                            state.playing = false;
                        }
                        clock.reset(&state);
                        dirty = true;
                    }
                    let index = state.frame(movie);
                    if previous != Some(index) {
                        let f = aiv_render_cpu::render_cached(
                            movie,
                            &p.assets,
                            movie.tick(index),
                            [W, 540],
                            &mut cache,
                        )?;
                        pixels.data_mut()[..f.data().len()].copy_from_slice(f.data());
                        if previous.is_none() {
                            state.playing = true;
                            clock.reset(&state);
                        }
                        previous = Some(index);
                        dirty = true;
                    }
                }
                if dirty {
                    toolbar(&mut pixels, &font, m, &state);
                    texture.update(None, pixels.data(), W as usize * 4)?;
                    canvas.clear();
                    canvas.copy(&texture, None, None).map_err(err)?;
                    canvas.present();
                    dirty = false;
                }
                std::thread::sleep(Duration::from_millis(if state.playing { 4 } else { 16 }));
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        #[test]
        fn transport_and_preview() {
            let project = aiv_compiler::open(
                &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/output/orbit.aiv"),
            )
            .unwrap();
            let m = &project.movie;
            let mut t = Transport::default();
            t.toggle(m.duration);
            assert!(t.playing);
            t.scrub(480, m.duration);
            assert_eq!(t.frame(m), 90);
            t.step(m, -1);
            assert_eq!(t.frame(m), 89);
            assert!(!t.playing);
            t.step(m, 1);
            assert_eq!(t.frame(m), 90);
            let mut p = Pixmap::new(W, H).unwrap();
            let frame = aiv_render_cpu::render(m, &project.assets, m.tick(90), [W, 540]).unwrap();
            p.data_mut()[..frame.data().len()].copy_from_slice(frame.data());
            let font = Font::from_bytes(
                include_bytes!("../../aiv-assets/fonts/NotoSans-Regular.ttf") as &[u8],
                Default::default(),
            )
            .unwrap();
            toolbar(&mut p, &font, Some(m), &t);
            if let Ok(path) = std::env::var("AIV_TEST_SCREEN") {
                p.save_png(path).unwrap();
            }
            t.tick = m.duration;
            t.toggle(m.duration);
            assert_eq!(t.tick, 0);
            assert!(t.playing);
        }
    }
}

#[cfg(feature = "player")]
pub use player::play;
