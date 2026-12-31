//! Phase E — Built-in Text-to-Speech (TTS) & Automatic Anime Mouth Lip-Sync Visemes.
//!
//! Supports:
//! 1. Local neural TTS binaries when present on host (`piper`, `espeak-ng`, `espeak`)
//! 2. Built-in 100% offline deterministic Klatt-style formant speech synthesizer (`builtin`)
//!    with zero external dependencies so TTS & auto lip-sync ALWAYS work anywhere!
//! 3. Deterministic phoneme-to-viseme alignment (`closed`, `A`, `E`, `I`, `O`, `U`)
//!    scaled cleanly to the exact output WAV duration for automatic anime mouth rigs.
use crate::synth::{SAMPLE_RATE, encode_stereo_wav};
use anyhow::{Context, Result, bail, ensure};
use std::{f64::consts::TAU, fs, process::Command};

#[derive(Clone, Debug, PartialEq)]
pub struct VisemeCue {
    pub start_sec: f64,
    pub end_sec: f64,
    /// One of: `"closed"`, `"A"`, `"E"`, `"I"`, `"O"`, `"U"`.
    pub viseme: &'static str,
}

#[derive(Clone, Debug)]
pub struct TtsResult {
    pub wav: Vec<u8>,
    pub duration_sec: f64,
    pub engine_used: String,
    pub visemes: Vec<VisemeCue>,
}

#[derive(Clone, Copy)]
struct VoiceProfile {
    base_f0: f64,
    formant_scale: f64,
    rate: f64,
}

fn voice_profile(voice: &str) -> VoiceProfile {
    match voice.trim().to_ascii_lowercase().as_str() {
        "hero" | "energetic" | "shonen" => VoiceProfile {
            base_f0: 165.0,
            formant_scale: 1.04,
            rate: 1.08,
        },
        "deep" | "captain" | "villain" => VoiceProfile {
            base_f0: 108.0,
            formant_scale: 0.88,
            rate: 0.94,
        },
        "bright" | "female" | "navigator" => VoiceProfile {
            base_f0: 235.0,
            formant_scale: 1.18,
            rate: 1.05,
        },
        "narrator" | "neutral" | "" => VoiceProfile {
            base_f0: 132.0,
            formant_scale: 0.96,
            rate: 1.0,
        },
        _ => VoiceProfile {
            base_f0: 150.0,
            formant_scale: 1.0,
            rate: 1.0,
        },
    }
}

/// Convert dialogue text into deterministic anime lip-sync viseme cues (`closed|A|E|I|O|U`).
pub fn text_to_visemes(text: &str, rate: f64) -> Vec<VisemeCue> {
    let rate = rate.clamp(0.5, 2.0);
    let mut cues: Vec<VisemeCue> = Vec::new();
    let mut t = 0.04;
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i].to_ascii_lowercase();
        let next = chars.get(i + 1).map(|c| c.to_ascii_lowercase());
        let (viseme, dur) = match ch {
            ' ' | '\t' | '\n' | '\u{3000}' => ("closed", 0.045 / rate),
            ',' | ';' | ':' | '、' => ("closed", 0.14 / rate),
            '.' | '!' | '?' | '。' | '！' | '？' => ("closed", 0.22 / rate),
            'a' => ("A", 0.095 / rate),
            'e' => ("E", 0.085 / rate),
            'i' | 'y' => ("I", 0.085 / rate),
            'o' => ("O", 0.095 / rate),
            'u' | 'w' => ("U", 0.090 / rate),
            'm' | 'b' | 'p' => ("closed", 0.060 / rate),
            'f' | 'v' => ("I", 0.055 / rate),
            's' | 'z' | 'c' | 'x' => ("I", 0.055 / rate),
            'r' | 'l' | 'n' | 'd' | 't' | 'k' | 'g' | 'h' | 'j' | 'q' => {
                // Co-articulate toward upcoming vowel if present
                let v = match next {
                    Some('a') => "A",
                    Some('o') => "O",
                    Some('u') => "U",
                    Some('e') => "E",
                    Some('i') => "I",
                    _ => "E",
                };
                (v, 0.048 / rate)
            }
            c if c.is_alphabetic() => {
                // Deterministic syllable cadence for Japanese/CJK/Unicode dialogue
                const CYCLE: [&str; 5] = ["A", "E", "O", "I", "U"];
                let v = CYCLE[(c as usize + i) % CYCLE.len()];
                (v, 0.090 / rate)
            }
            _ => {
                i += 1;
                continue;
            }
        };
        let end = t + dur;
        if let Some(last) = cues.last_mut()
            && last.viseme == viseme
        {
            last.end_sec = end;
        } else {
            cues.push(VisemeCue {
                start_sec: t,
                end_sec: end,
                viseme,
            });
        }
        t = end;
        i += 1;
    }
    if cues.is_empty() {
        cues.push(VisemeCue {
            start_sec: 0.0,
            end_sec: 0.4,
            viseme: "closed",
        });
    } else {
        cues.push(VisemeCue {
            start_sec: t,
            end_sec: t + 0.08,
            viseme: "closed",
        });
    }
    cues
}

fn scale_visemes(mut cues: Vec<VisemeCue>, actual_dur: f64) -> Vec<VisemeCue> {
    let total = cues.last().map_or(0.0, |c| c.end_sec);
    if total > 1e-4 && actual_dur > 1e-4 {
        let ratio = actual_dur / total;
        for c in &mut cues {
            c.start_sec *= ratio;
            c.end_sec *= ratio;
        }
    }
    cues
}

fn formant_triplet(viseme: &str) -> ([f64; 3], f64) {
    match viseme {
        "A" => ([730.0, 1090.0, 2440.0], 1.0),
        "E" => ([530.0, 1840.0, 2480.0], 0.92),
        "I" => ([270.0, 2290.0, 3010.0], 0.85),
        "O" => ([570.0, 840.0, 2410.0], 0.95),
        "U" => ([300.0, 870.0, 2240.0], 0.88),
        _ => ([220.0, 600.0, 1800.0], 0.0),
    }
}

/// Pure-Rust deterministic Klatt-inspired formant speech synthesizer (always available offline).
fn synthesize_builtin(
    text: &str,
    profile: VoiceProfile,
    rate: f64,
) -> Result<(Vec<u8>, Vec<VisemeCue>)> {
    let cues = text_to_visemes(text, rate * profile.rate);
    let dur = cues.last().map_or(0.4, |c| c.end_sec).clamp(0.25, 45.0);
    let n = (dur * f64::from(SAMPLE_RATE)).round() as usize;
    let sr = f64::from(SAMPLE_RATE);
    let mut frames = vec![[0.0; 2]; n];

    // Exciting question/exclamation intonation contour
    let is_exclaim = text.trim_end().ends_with('!') || text.trim_end().ends_with('！');
    let is_question = text.trim_end().ends_with('?') || text.trim_end().ends_with('？');

    // Simple 2-pole resonator state for F1, F2, F3 + smooth formant interpolation
    let mut y1 = [0.0f64; 3];
    let mut y2 = [0.0f64; 3];
    let mut cur_f = formant_triplet(cues[0].viseme).0;
    let mut fric_hp = 0.0f64;
    let mut prev_noise = 0.0f64;
    let mut glot_phase = 0.0;
    let mut cue_idx = 0usize;
    let mut noise_state = 0x517cc1b727220a95u64;

    for (i, out) in frames.iter_mut().enumerate() {
        let t = i as f64 / sr;
        let u = t / dur;
        while cue_idx + 1 < cues.len() && t >= cues[cue_idx].end_sec {
            cue_idx += 1;
        }
        let cue = &cues[cue_idx];
        let seg_len = (cue.end_sec - cue.start_sec).max(0.01);
        let seg_u = ((t - cue.start_sec) / seg_len).clamp(0.0, 1.0);
        let seg_env = (seg_u * 6.0).min(1.0) * ((1.0 - seg_u) * 6.0).min(1.0);

        let (target_formants, amp) = formant_triplet(cue.viseme);
        for k in 0..3 {
            cur_f[k] += 0.012 * (target_formants[k] - cur_f[k]);
        }
        let contour = if is_question {
            1.0 + 0.24 * u * u
        } else if is_exclaim {
            1.14 - 0.10 * u + 0.08 * (u * TAU * 1.5).sin()
        } else {
            1.06 - 0.14 * u + 0.04 * (u * TAU * 2.0).sin()
        };
        let f0 = profile.base_f0 * contour;
        glot_phase = (glot_phase + f0 / sr) % 1.0;
        // Soft glottal pulse + slight breathiness + consonant onset burst
        noise_state ^= noise_state << 13;
        noise_state ^= noise_state >> 7;
        noise_state ^= noise_state << 17;
        let white = ((noise_state >> 11) as f64 / ((1u64 << 53) as f64)) * 2.0 - 1.0;
        fric_hp = 0.72 * (fric_hp + white - prev_noise);
        prev_noise = white;
        let breath = white * 0.055;
        let onset_burst = if amp > 0.0 && seg_u < 0.14 {
            fric_hp * (1.0 - seg_u / 0.14) * 0.20
        } else {
            0.0
        };
        let glottal = if glot_phase < 0.35 {
            (glot_phase / 0.35 * std::f64::consts::PI).sin()
        } else {
            -0.18 * ((glot_phase - 0.35) / 0.65 * std::f64::consts::PI).sin()
        };
        let exc = (glottal + breath) * amp * seg_env;

        let mut sig = onset_burst * 0.35;
        for (k, &bw) in [90.0, 130.0, 210.0].iter().enumerate() {
            let fk = (cur_f[k] * profile.formant_scale).clamp(120.0, 6000.0);
            let r = (-std::f64::consts::PI * bw / sr).exp();
            let a1 = -2.0 * r * (TAU * fk / sr).cos();
            let a2 = r * r;
            let gain = 1.0 - r;
            let y = gain * exc - a1 * y1[k] - a2 * y2[k];
            y2[k] = y1[k];
            y1[k] = y;
            let weight = [0.65, 0.38, 0.18][k];
            sig += y * weight;
        }
        let s = sig * 2.1;
        *out = [s, s];
    }

    let wav = encode_stereo_wav(&frames)?;
    Ok((wav, cues))
}

fn try_external_tts(
    engine: &str,
    text: &str,
    voice: &str,
    rate: f64,
) -> Result<Option<(Vec<u8>, String)>> {
    let dir = tempfile::tempdir()?;
    let raw_wav = dir.path().join("raw.wav");
    let norm_wav = dir.path().join("norm.wav");
    let ran = match engine {
        "espeak" | "espeak-ng" => {
            let bin = if Command::new("espeak-ng").arg("--version").output().is_ok() {
                "espeak-ng"
            } else if Command::new("espeak").arg("--version").output().is_ok() {
                "espeak"
            } else {
                return Ok(None);
            };
            let pitch = match voice.trim().to_ascii_lowercase().as_str() {
                "deep" | "captain" | "villain" => "32",
                "bright" | "female" | "navigator" => "70",
                "hero" | "energetic" => "58",
                _ => "48",
            };
            let wpm = ((175.0 * rate).round() as i32).clamp(80, 400).to_string();
            let status = Command::new(bin)
                .args(["-p", pitch, "-s", &wpm, "-w"])
                .arg(&raw_wav)
                .arg("--")
                .arg(text)
                .status()?;
            if status.success() && raw_wav.exists() {
                Some(bin.to_owned())
            } else {
                None
            }
        }
        "piper" => {
            if Command::new("piper").arg("--help").output().is_err() {
                return Ok(None);
            }
            let Ok(model) = std::env::var("AIV_PIPER_MODEL") else {
                return Ok(None);
            };
            let mut child = Command::new("piper")
                .args(["--model", &model, "--output_file"])
                .arg(&raw_wav)
                .stdin(std::process::Stdio::piped())
                .spawn()?;
            if let Some(mut stdin) = child.stdin.take() {
                use std::io::Write;
                let _ = writeln!(stdin, "{text}");
            }
            let status = child.wait()?;
            if status.success() && raw_wav.exists() {
                Some("piper".to_owned())
            } else {
                None
            }
        }
        _ => None,
    };
    let Some(used) = ran else {
        return Ok(None);
    };
    // Normalize to canonical 48 kHz stereo PCM16 WAV via ffmpeg (or accept directly if already 48kHz PCM16).
    let raw_bytes = fs::read(&raw_wav)?;
    if crate::parse(&raw_bytes).is_ok() {
        return Ok(Some((raw_bytes, used)));
    }
    let ff = Command::new("ffmpeg")
        .args(["-y", "-v", "error", "-i"])
        .arg(&raw_wav)
        .args(["-ar", "48000", "-ac", "2", "-c:a", "pcm_s16le"])
        .arg(&norm_wav)
        .status()
        .context("ffmpeg normalization for external TTS")?;
    ensure!(
        ff.success() && norm_wav.exists(),
        "ffmpeg failed to normalize TTS WAV"
    );
    Ok(Some((fs::read(&norm_wav)?, used)))
}

/// Synthesize speech audio + automatic anime mouth lip-sync visemes.
///
/// `engine`: `"builtin"` (default deterministic offline formant synth), `"auto"`
/// (prefers local `piper` -> `espeak-ng` -> `builtin`), `"piper"`, or `"espeak"`.
pub fn synthesize(text: &str, voice: &str, engine: &str, rate: f64) -> Result<TtsResult> {
    let trimmed = text.trim();
    ensure!(
        !trimmed.is_empty() && trimmed.len() <= 2000,
        "TTS text must be 1..=2000 characters"
    );
    let profile = voice_profile(voice);
    let eng = engine.trim().to_ascii_lowercase();
    let eff_rate = (rate * profile.rate).clamp(0.5, 2.0);
    let base_cues = text_to_visemes(trimmed, eff_rate);

    match eng.as_str() {
        "" | "builtin" | "formant" => {
            let (wav, visemes) = synthesize_builtin(trimmed, profile, rate)?;
            let ticks = crate::parse(&wav)?.frames();
            Ok(TtsResult {
                wav,
                duration_sec: ticks as f64 / f64::from(SAMPLE_RATE),
                engine_used: "builtin-formant".into(),
                visemes,
            })
        }
        "auto" => {
            for cand in ["piper", "espeak"] {
                if let Ok(Some((wav, used))) = try_external_tts(cand, trimmed, voice, eff_rate) {
                    let ticks = crate::parse(&wav)?.frames();
                    let dur = ticks as f64 / f64::from(SAMPLE_RATE);
                    return Ok(TtsResult {
                        wav,
                        duration_sec: dur,
                        engine_used: used,
                        visemes: scale_visemes(base_cues, dur),
                    });
                }
            }
            let (wav, visemes) = synthesize_builtin(trimmed, profile, rate)?;
            let ticks = crate::parse(&wav)?.frames();
            Ok(TtsResult {
                wav,
                duration_sec: ticks as f64 / f64::from(SAMPLE_RATE),
                engine_used: "builtin-formant".into(),
                visemes,
            })
        }
        "piper" | "espeak" | "espeak-ng" => {
            let Some((wav, used)) = try_external_tts(&eng, trimmed, voice, eff_rate)? else {
                bail!(
                    "TTS engine '{eng}' is not installed (or AIV_PIPER_MODEL not set). Use engine 'builtin' or 'auto'."
                );
            };
            let ticks = crate::parse(&wav)?.frames();
            let dur = ticks as f64 / f64::from(SAMPLE_RATE);
            Ok(TtsResult {
                wav,
                duration_sec: dur,
                engine_used: used,
                visemes: scale_visemes(base_cues, dur),
            })
        }
        other => bail!("unknown TTS engine '{other}'. Use builtin, auto, piper, or espeak"),
    }
}
