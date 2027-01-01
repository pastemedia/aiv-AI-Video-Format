//! Phase D — Built-in Deterministic Procedural Anime SFX & BPM-Locked Score Synthesizer.
//!
//! Generates lossless 48 kHz 16-bit stereo RIFF/WAVE bytes directly in pure Rust
//! with zero external model downloads, keeping `.aiv` containers 100% offline,
//! deterministic, and copyright-free.
use anyhow::{Result, bail, ensure};
use std::f64::consts::TAU;

pub const SAMPLE_RATE: u32 = 48_000;

struct Rng(u64);
impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed.wrapping_add(0x9e37_79b9_7f4a_7c15))
    }
    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    fn white(&mut self) -> f64 {
        ((self.next_u64() >> 11) as f64 / ((1u64 << 53) as f64)) * 2.0 - 1.0
    }
}

/// Encode stereo float samples `[-1.0, 1.0]` into a canonical 48 kHz PCM16 stereo WAV.
pub fn encode_stereo_wav(frames: &[[f64; 2]]) -> Result<Vec<u8>> {
    ensure!(!frames.is_empty(), "cannot encode empty WAV");
    let data_bytes = frames.len() * 4;
    ensure!(
        data_bytes <= 128 * 1024 * 1024,
        "synthesized WAV exceeds 128 MiB"
    );
    let mut out = Vec::with_capacity(44 + data_bytes);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&((36 + data_bytes) as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&2u16.to_le_bytes()); // stereo
    out.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    out.extend_from_slice(&(SAMPLE_RATE * 4).to_le_bytes());
    out.extend_from_slice(&4u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data_bytes as u32).to_le_bytes());
    for &[l, r] in frames {
        let sl = (l.tanh() * 30500.0).round().clamp(-32768.0, 32767.0) as i16;
        let sr = (r.tanh() * 30500.0).round().clamp(-32768.0, 32767.0) as i16;
        out.extend_from_slice(&sl.to_le_bytes());
        out.extend_from_slice(&sr.to_le_bytes());
    }
    Ok(out)
}

pub const SFX_PRESETS: &[&str] = &[
    "sword-slash",
    "metal-clash",
    "whoosh",
    "punch-impact",
    "haki-boom",
    "explosion",
    "energy-charge",
    "taiko-hit",
    "ocean-waves",
    "wind-gust",
    "thunder",
    "sparkle",
    "riser",
    "heartbeat",
];

pub const MUSIC_MOODS: &[&str] = &[
    "pirate-adventure",
    "anime-battle",
    "emotional",
    "mystery",
    "victory",
];

/// Synthesize a deterministic 48 kHz stereo anime SFX WAV from a preset name.
pub fn render_sfx(
    preset: &str,
    duration_sec: Option<f64>,
    pitch: f64,
    seed: u64,
) -> Result<Vec<u8>> {
    let p = preset.trim().to_ascii_lowercase();
    let pitch = pitch.clamp(0.25, 4.0);
    let def_dur = match p.as_str() {
        "sword-slash" | "slash" => 0.45,
        "metal-clash" | "clash" => 0.75,
        "whoosh" => 0.55,
        "punch-impact" | "punch" | "impact" => 0.40,
        "haki-boom" | "sub-boom" => 1.35,
        "explosion" => 1.60,
        "energy-charge" | "charge" => 1.40,
        "taiko-hit" | "dramatic-hit" | "taiko" => 0.90,
        "ocean-waves" | "ocean" => 4.0,
        "wind-gust" | "wind" => 3.0,
        "thunder" => 2.2,
        "sparkle" | "chime" => 0.95,
        "riser" => 1.80,
        "heartbeat" => 1.20,
        other => bail!(
            "unknown SFX preset '{other}'. Available: {}",
            SFX_PRESETS.join(", ")
        ),
    };
    let dur = duration_sec.unwrap_or(def_dur).clamp(0.08, 20.0);
    let n = (dur * f64::from(SAMPLE_RATE)).round() as usize;
    let sr = f64::from(SAMPLE_RATE);
    let mut buf = vec![[0.0; 2]; n];
    let mut rng = Rng::new(seed);

    let mut lp = 0.0;
    let mut lp2 = 0.0;
    let mut phase = 0.0;
    let mut phase2 = 0.0;

    for (i, out) in buf.iter_mut().enumerate() {
        let t = i as f64 / sr;
        let u = t / dur;
        let noise = rng.white();
        let (l, r) = match p.as_str() {
            "sword-slash" | "slash" => {
                // High-Q sweeping air cut + metallic ring
                let fc = (5200.0 * (-u * 3.8).exp() + 420.0) * pitch;
                let a = (TAU * fc / sr).min(0.95);
                lp += a * (noise - lp);
                let hp = noise - lp;
                let env = (u * 18.0).min(1.0) * (1.0 - u).powf(2.2);
                let ring_f = (2400.0 - 900.0 * u) * pitch;
                phase += TAU * ring_f / sr;
                phase2 += TAU * (ring_f * 1.49) / sr;
                let metal = (phase.sin() + 0.5 * phase2.sin()) * (-t * 11.0).exp() * 0.35;
                let sig = (hp * 0.85 + metal) * env;
                let pan = (u * 2.0 - 1.0) * 0.55;
                (sig * (1.0 - pan.max(0.0)), sig * (1.0 + pan.min(0.0)))
            }
            "metal-clash" | "clash" => {
                let env = (-t * 5.2).exp();
                let mut sum = 0.0;
                for &(ratio, amp) in &[
                    (1.0, 0.42),
                    (1.41, 0.30),
                    (2.76, 0.24),
                    (3.92, 0.18),
                    (5.43, 0.12),
                ] {
                    sum += (TAU * 780.0 * pitch * ratio * t).sin() * amp;
                }
                let hit = noise * (-t * 55.0).exp() * 0.75;
                let sig = (sum * env + hit) * 0.9;
                (sig, sig * 0.96)
            }
            "whoosh" => {
                let arch = (u * std::f64::consts::PI).sin().powf(1.4);
                let fc = (220.0 + 2600.0 * arch) * pitch;
                let a = (TAU * fc / sr).min(0.85);
                lp += a * (noise - lp);
                lp2 += (a * 0.35) * (lp - lp2);
                let bp = (lp - lp2) * 2.4 * arch;
                let pan = (u * 2.0 - 1.0) * 0.75;
                (bp * (1.0 - pan.max(0.0)), bp * (1.0 + pan.min(0.0)))
            }
            "punch-impact" | "punch" | "impact" => {
                let freq = (190.0 * (-t * 28.0).exp() + 42.0) * pitch;
                phase += TAU * freq / sr;
                let body = phase.sin() * (-t * 14.0).exp() * 1.1;
                let crack = noise * (-t * 48.0).exp() * 0.65;
                let s = body + crack;
                (s, s)
            }
            "haki-boom" | "sub-boom" => {
                // Iconic anime Conqueror Haki sub-drop + pressure crackle
                let freq = (105.0 * (-t * 4.5).exp() + 28.0) * pitch;
                phase += TAU * freq / sr;
                phase2 += TAU * (freq * 2.02) / sr;
                let sub = (phase.sin() * 0.95 + phase2.sin() * 0.25) * (-t * 2.2).exp();
                let a = (TAU * 900.0 / sr).min(0.5);
                lp += a * (noise - lp);
                let shock = lp * (-t * 6.5).exp() * 0.75;
                let pulse = 1.0 + 0.22 * (TAU * 11.0 * t).sin() * (-t * 2.0).exp();
                let s = (sub + shock) * pulse;
                (s, s * (0.94 + 0.06 * (t * 25.0).sin()))
            }
            "explosion" => {
                let freq = (88.0 * (-t * 5.0).exp() + 24.0) * pitch;
                phase += TAU * freq / sr;
                let sub = phase.sin() * (-t * 2.6).exp() * 0.95;
                let fc = 1400.0 * (-t * 2.4).exp() + 120.0;
                let a = (TAU * fc / sr).min(0.7);
                lp += a * (noise - lp);
                let rumble = lp * (-t * 1.9).exp() * 1.4;
                let s = sub + rumble;
                (s * 0.95, s * 1.0)
            }
            "energy-charge" | "charge" => {
                let freq = (140.0 + 760.0 * u * u) * pitch;
                phase += TAU * freq / sr;
                phase2 += TAU * (freq * 1.503) / sr;
                let trem_phase = TAU * (8.0 * t + 11.0 * t * u);
                let trem = 0.65 + 0.35 * trem_phase.sin();
                let env = u.powf(0.7) * (1.0 - (u - 0.92).max(0.0) / 0.08);
                let s = (phase.sin() * 0.55 + phase2.sin() * 0.35 + noise * 0.08) * trem * env;
                (s, s * 0.97)
            }
            "taiko-hit" | "dramatic-hit" | "taiko" => {
                let freq = (155.0 * (-t * 16.0).exp() + 62.0) * pitch;
                phase += TAU * freq / sr;
                phase2 += TAU * (freq * 1.58) / sr;
                let drum = (phase.sin() * 0.95 + phase2.sin() * 0.32) * (-t * 4.4).exp();
                let rim = noise * (-t * 75.0).exp() * 0.55;
                let s = drum + rim;
                (s, s)
            }
            "ocean-waves" | "ocean" => {
                let swell_l = 0.35 + 0.65 * (0.5 + 0.5 * (TAU * t / dur * 1.0).sin()).powf(1.6);
                let swell_r =
                    0.35 + 0.65 * (0.5 + 0.5 * (TAU * t / dur * 1.0 + 0.45).sin()).powf(1.6);
                let a = (TAU * (260.0 + 680.0 * swell_l) * pitch / sr).min(0.4);
                lp += a * (noise - lp);
                lp2 += (a * 0.5) * (lp - lp2);
                let fade = (t / 0.15).min(1.0) * ((dur - t) / 0.15).min(1.0);
                (lp2 * swell_l * 1.8 * fade, lp * swell_r * 1.4 * fade)
            }
            "wind-gust" | "wind" => {
                let gust = 0.25 + 0.75 * (0.5 + 0.5 * (TAU * t / dur).sin());
                let fc = (300.0 + 1100.0 * gust) * pitch;
                let a = (TAU * fc / sr).min(0.5);
                lp += a * (noise - lp);
                lp2 += (a * 0.45) * (lp - lp2);
                let s = (lp - lp2) * 2.2 * gust;
                let fade = (t / 0.12).min(1.0) * ((dur - t) / 0.12).min(1.0);
                (s * fade, s * 0.9 * fade)
            }
            "thunder" => {
                let crack = noise * (-t * 28.0).exp() * 0.85;
                let fc = 260.0 * (-t * 1.1).exp() + 55.0;
                let a = (TAU * fc / sr).min(0.3);
                lp += a * (noise - lp);
                let rumble = lp * (2.6 * (-t * 1.3).exp() * (0.65 + 0.35 * (t * 9.0).sin()));
                let s = crack + rumble;
                (s, s * 0.92)
            }
            "sparkle" | "chime" => {
                let notes = [523.25, 659.25, 783.99, 1046.5, 1318.5, 1567.98];
                let mut s = 0.0;
                for (k, &f0) in notes.iter().enumerate() {
                    let onset = k as f64 * 0.065;
                    if t >= onset {
                        let dt_n = t - onset;
                        s += (TAU * f0 * pitch * dt_n).sin() * (-dt_n * 6.5).exp() * 0.25;
                    }
                }
                (s, s * 0.95)
            }
            "riser" => {
                let freq = (110.0 * (2.0f64).powf(u * 4.2)) * pitch;
                phase += TAU * freq / sr;
                let a = (TAU * (400.0 + 4500.0 * u * u) / sr).min(0.8);
                lp += a * (noise - lp);
                let env = u.powf(1.5) * (1.0 - (u - 0.96).max(0.0) / 0.04);
                let s = (phase.sin() * 0.45 + lp * 0.75) * env;
                (s, s)
            }
            _ => {
                // heartbeat: exact phase integral of (62 * exp(-10*d) + 34) * pitch
                let beat = |t0: f64| -> f64 {
                    if t < t0 {
                        return 0.0;
                    }
                    let d = t - t0;
                    let ph = TAU * pitch * (6.2 * (1.0 - (-10.0 * d).exp()) + 34.0 * d);
                    ph.sin() * (-d * 14.0).exp()
                };
                let s = beat(0.05) * 0.95 + beat(0.32) * 0.65;
                (s, s)
            }
        };
        *out = [l, r];
    }
    encode_stereo_wav(&buf)
}

fn midi_hz(note: i32) -> f64 {
    440.0 * 2.0f64.powf((note - 69) as f64 / 12.0)
}

/// Synthesize a BPM-locked, multi-track anime background score WAV in pure Rust.
pub fn render_music(mood: &str, bpm: f64, duration_sec: f64, seed: u64) -> Result<Vec<u8>> {
    let m = mood.trim().to_ascii_lowercase();
    ensure!(
        MUSIC_MOODS.contains(&m.as_str()),
        "unknown music mood '{m}'. Available: {}",
        MUSIC_MOODS.join(", ")
    );
    let bpm = bpm.clamp(60.0, 200.0);
    let dur = duration_sec.clamp(1.0, 60.0);
    let n = (dur * f64::from(SAMPLE_RATE)).round() as usize;
    let sr = f64::from(SAMPLE_RATE);
    let beat_sec = 60.0 / bpm;
    let step_sec = beat_sec * 0.5; // 8th-note grid

    // 4-bar diatonic chords (MIDI root, third semitone interval), melody motifs, energy, drums.
    let (chords, melody, energy, has_drums): ([(i32, i32); 4], [i32; 16], f64, bool) =
        match m.as_str() {
            "pirate-adventure" => (
                // Dm - C - Bb - C heroic sea shanty progression
                [(50, 3), (48, 4), (46, 4), (48, 4)],
                [
                    62, 65, 69, 69, 70, 69, 65, 62, 60, 64, 67, 69, 67, 65, 64, 62,
                ],
                0.95,
                true,
            ),
            "anime-battle" => (
                // Am - F - G - E driving shonen battle
                [(45, 3), (41, 4), (43, 4), (40, 4)],
                [
                    69, 69, 72, 76, 74, 72, 71, 69, 65, 69, 72, 74, 76, 79, 76, 74,
                ],
                1.15,
                true,
            ),
            "emotional" => (
                // C - Am - F - G warm nostalgic strings & piano
                [(48, 4), (45, 3), (41, 4), (43, 4)],
                [
                    64, 67, 72, 71, 69, 67, 64, 62, 60, 64, 67, 69, 67, 64, 62, 60,
                ],
                0.65,
                false,
            ),
            "mystery" => (
                // Am - Bb - Am - Gm Phrygian suspense pulse
                [(45, 3), (46, 4), (45, 3), (43, 3)],
                [
                    57, 58, 64, 58, 57, 60, 58, 57, 62, 64, 60, 58, 57, 55, 57, 57,
                ],
                0.60,
                false,
            ),
            _ => (
                // victory: C - F - G - C bright anime fanfare
                [(48, 4), (53, 4), (55, 4), (48, 4)],
                [
                    72, 74, 76, 79, 76, 79, 84, 84, 79, 76, 74, 72, 74, 76, 79, 84,
                ],
                1.0,
                true,
            ),
        };

    let mut buf = vec![[0.0; 2]; n];
    let mut rng = Rng::new(seed);
    let mut snare_lp = 0.0;
    let mut bass_phase = 0.0;
    let mut pad_phases = [0.0f64; 3];
    let mut lead_phase = 0.0;
    let mut kick_phase = 0.0;
    let mut prev_step = usize::MAX;

    for (i, out) in buf.iter_mut().enumerate() {
        let t = i as f64 / sr;
        let step_f = t / step_sec;
        let step = step_f.floor() as usize;
        let step_t = (step_f - step as f64) * step_sec;
        let bar = (step / 8) % 4;
        let step_in_bar = step % 8;

        if step != prev_step {
            kick_phase = 0.0;
            prev_step = step;
        }

        let (root, third_iv) = chords[bar];
        let third = root + third_iv;
        let fifth = root + 7;

        // 1. Driving bassline on 8th/quarter notes (phase-continuous)
        let bass_f = midi_hz(root - 12);
        bass_phase = (bass_phase + TAU * bass_f / sr) % TAU;
        let bass_env = (-step_t * (if has_drums { 7.5 } else { 3.0 })).exp();
        let bass =
            (bass_phase.sin() * 0.7 + (bass_phase * 2.0).sin() * 0.25) * bass_env * 0.28 * energy;

        // 2. Warm brass/string chord pad (diatonic triad, phase-continuous)
        let mut pad_l = 0.0;
        let mut pad_r = 0.0;
        for (idx, &mn) in [root, third, fifth].iter().enumerate() {
            let f = midi_hz(mn + 12);
            let detune = 1.0 + (idx as f64 - 1.0) * 0.0025;
            pad_phases[idx] = (pad_phases[idx] + TAU * f * detune / sr) % TAU;
            let ph = pad_phases[idx];
            let osc = (ph.sin() * 0.6 + (ph * 2.0).sin() * 0.22 + (ph * 3.0).sin() * 0.1) * 0.11;
            if idx % 2 == 0 {
                pad_l += osc;
                pad_r += osc * 0.85;
            } else {
                pad_l += osc * 0.85;
                pad_r += osc;
            }
        }

        // 3. Heroic lead melody (true phase-accumulated FM vibrato)
        let mel_note = melody[step % melody.len()];
        let mel_f = midi_hz(mel_note);
        let mel_att = (step_t / 0.015).min(1.0);
        let mel_dec = (-step_t * (if has_drums { 4.8 } else { 2.8 })).exp();
        let vib = 1.0 + 0.004 * (TAU * 5.5 * t).sin();
        lead_phase = (lead_phase + TAU * mel_f * vib / sr) % TAU;
        let lead = (lead_phase.sin() * 0.62
            + (lead_phase * 2.0).sin() * 0.26
            + (lead_phase * 3.0).sin() * 0.12)
            * mel_att
            * mel_dec
            * 0.22
            * energy;

        // 4. Taiko / kick / snare / hi-hat percussion locked to BPM
        let mut perc = 0.0;
        let noise = rng.white();
        if has_drums {
            // Kick / taiko on beats 1 & 3 (steps 0, 4, plus syncopated 6 in battle/pirate)
            if step_in_bar == 0 || step_in_bar == 4 || (step_in_bar == 6 && m != "victory") {
                let kf = 135.0 * (-step_t * 24.0).exp() + 48.0;
                kick_phase += TAU * kf / sr;
                perc += kick_phase.sin() * (-step_t * 14.0).exp() * 0.42;
            }
            // Snare on beats 2 & 4 (steps 2, 6)
            if step_in_bar == 2 || step_in_bar == 6 {
                snare_lp += 0.35 * (noise - snare_lp);
                perc += (noise - snare_lp * 0.5) * (-step_t * 22.0).exp() * 0.24;
            }
            // Crisp 8th-note hi-hat
            perc += noise * (-step_t * 65.0).exp() * 0.07;
        }

        let fade = (t / 0.06).min(1.0) * ((dur - t) / 0.15).min(1.0);
        *out = [
            (bass + pad_l + lead * 0.92 + perc) * fade,
            (bass + pad_r + lead * 1.0 + perc) * fade,
        ];
    }

    encode_stereo_wav(&buf)
}
