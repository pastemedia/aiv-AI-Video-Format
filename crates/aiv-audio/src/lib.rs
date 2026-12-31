//! PCM samples and timeline ticks share a 48 kHz clock.
pub mod synth;
pub mod tts;
use aiv_ir::Movie;
use anyhow::{Context, Result, ensure};
use std::{collections::BTreeMap, io::Write};

pub struct Wave<'a> {
    pub channels: usize,
    data: &'a [u8],
}
impl Wave<'_> {
    pub fn frames(&self) -> u64 {
        (self.data.len() / (2 * self.channels)) as u64
    }
    /// Root mean square amplitude across channels in a frame interval.
    pub fn rms(&self, start: u64, end: u64) -> f64 {
        let end = end.min(self.frames());
        if start >= end {
            return 0.;
        }
        let mut sum = 0.;
        for i in start..end {
            for c in 0..self.channels {
                let v = self.sample(i as usize, c);
                sum += v * v;
            }
        }
        (sum / ((end - start) as f64 * self.channels as f64)).sqrt() / 32768.
    }
    fn sample(&self, i: usize, c: usize) -> f64 {
        let k = 2 * (i * self.channels + c % self.channels);
        i16::from_le_bytes([self.data[k], self.data[k + 1]]) as f64
    }
}
fn word(b: &[u8]) -> usize {
    u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize
}
pub fn parse(bytes: &[u8]) -> Result<Wave<'_>> {
    ensure!(
        bytes.len() >= 12
            && bytes.starts_with(b"RIFF")
            && &bytes[8..12] == b"WAVE"
            && word(&bytes[4..]) == bytes.len() - 8,
        "invalid RIFF/WAVE length or signature"
    );
    let mut rest = &bytes[12..];
    let mut channels = None;
    let mut samples = None;
    let mut count = 0;
    while !rest.is_empty() {
        count += 1;
        ensure!(count <= 1024 && rest.len() >= 8, "invalid WAV chunk table");
        let n = word(&rest[4..]);
        let body = &rest[8..];
        ensure!(n <= body.len(), "truncated WAV chunk");
        let chunk = &body[..n];
        match &rest[..4] {
            b"fmt " => {
                ensure!(
                    channels.is_none()
                        && n >= 16
                        && chunk[..2] == [1, 0]
                        && chunk[14..16] == [16, 0]
                        && word(&chunk[4..]) == 48000,
                    "unsupported WAV format, expected PCM16 at 48000 Hz"
                );
                let c = u16::from_le_bytes([chunk[2], chunk[3]]) as usize;
                ensure!(
                    matches!(c, 1 | 2)
                        && word(&chunk[8..]) == 96000 * c
                        && chunk[12..14] == [(2 * c) as u8, 0],
                    "invalid WAV channels or stride"
                );
                channels = Some(c);
            }
            b"data" => {
                ensure!(samples.replace(chunk).is_none(), "duplicate WAV data");
            }
            _ => {}
        }
        rest = body.get(n + n % 2..).context("missing WAV padding")?;
    }
    let channels = channels.context("missing WAV format")?;
    let data = samples.context("missing WAV data")?;
    ensure!(
        !data.is_empty() && data.len() % (channels * 2) == 0,
        "incomplete PCM frame"
    );
    Ok(Wave { channels, data })
}

pub fn has_audio(movie: &Movie) -> bool {
    !movie.audio.is_empty() || movie.scenes.iter().any(|s| !s.audio.is_empty())
}

pub fn sources<'a>(
    movie: &Movie,
    assets: &'a BTreeMap<String, Vec<u8>>,
) -> Result<BTreeMap<String, Wave<'a>>> {
    let mut waves = BTreeMap::new();
    for clip in movie
        .audio
        .iter()
        .chain(movie.scenes.iter().flat_map(|s| &s.audio))
    {
        if !waves.contains_key(&clip.asset) {
            let bytes = assets.get(&clip.asset).context("missing WAV")?;
            waves.insert(clip.asset.clone(), parse(bytes)?);
        }
        let offset = clip.offset.unwrap_or(0);
        let need = clip
            .end
            .checked_sub(clip.start)
            .and_then(|len| len.checked_add(offset));
        ensure!(
            clip.end > clip.start
                && waves[&clip.asset].frames() > offset
                && (clip.mix.as_ref().is_some_and(|m| m.looping)
                    || need.is_some_and(|n| waves[&clip.asset].frames() >= n)),
            "clip exceeds WAV duration: {}",
            clip.asset
        );
    }
    Ok(waves)
}

/// Write a bounded stereo mix without allocating a movie-length buffer.
pub fn write_wav(
    movie: &Movie,
    assets: &BTreeMap<String, Vec<u8>>,
    mut out: impl Write,
) -> Result<()> {
    ensure!(has_audio(movie), "no audio clips");
    let waves = sources(movie, assets)?;
    let size = u32::try_from(
        movie
            .duration
            .checked_mul(4)
            .context("WAV budget exceeded")?,
    )
    .context("WAV budget exceeded")?;
    let len = size.checked_add(36).context("WAV budget exceeded")?;
    out.write_all(b"RIFF")?;
    out.write_all(&len.to_le_bytes())?;
    out.write_all(b"WAVEfmt ")?;
    for n in [16u32, 0x00020001, 48000, 192000, 0x00100004] {
        out.write_all(&n.to_le_bytes())?;
    }
    out.write_all(b"data")?;
    out.write_all(&size.to_le_bytes())?;
    let mut samples = [0i16; 8192];
    let mut bytes = Vec::with_capacity(16384);
    for start in (0..movie.duration).step_by(4096) {
        let frames = (movie.duration - start).min(4096) as usize;
        let part = &mut samples[..frames * 2];
        mix_into(movie, &waves, start, part);
        bytes.clear();
        for sample in part {
            bytes.extend_from_slice(&sample.to_le_bytes());
        }
        out.write_all(&bytes)?;
    }
    Ok(())
}

// Deterministic stereo reflection taps (samples at 48 kHz) for stateless seek-exact room reverb.
const REVERB_L: [(u64, f64); 6] = [
    (1087, 0.34),
    (1789, 0.25),
    (2857, 0.19),
    (4391, 0.14),
    (6199, 0.10),
    (8623, 0.07),
];
const REVERB_R: [(u64, f64); 6] = [
    (1153, 0.34),
    (1907, 0.25),
    (3041, 0.19),
    (4567, 0.14),
    (6481, 0.10),
    (8963, 0.07),
];

const REVERB_MAX_DELAY: u64 = 8963;

fn wave_sample_at(wave: &Wave<'_>, pos: u64, offset: u64, looping: bool, ch: usize) -> f64 {
    let span = wave.frames().saturating_sub(offset);
    if span == 0 {
        return 0.0;
    }
    let idx = if looping {
        (pos % span) + offset
    } else if pos < span {
        pos + offset
    } else {
        return 0.0;
    };
    wave.sample(idx as usize, ch)
}

struct ClipFilter {
    lp_alpha: Option<f64>,
    hp_alpha: Option<f64>,
    lp_y: [f64; 2],
    hp_y: [f64; 2],
    hp_prev_x: [f64; 2],
}

impl ClipFilter {
    fn new(
        wave: &Wave<'_>,
        first_pos: u64,
        offset: u64,
        looping: bool,
        lowpass: Option<f64>,
        highpass: Option<f64>,
    ) -> Self {
        let dt = 1.0 / 48000.0;
        let lp_alpha = lowpass.map(|fc| {
            let rc = 1.0 / (std::f64::consts::TAU * fc);
            dt / (rc + dt)
        });
        let hp_alpha = highpass.map(|fc| {
            let rc = 1.0 / (std::f64::consts::TAU * fc);
            rc / (rc + dt)
        });
        let mut f = Self {
            lp_alpha,
            hp_alpha,
            lp_y: [0.0; 2],
            hp_y: [0.0; 2],
            hp_prev_x: [0.0; 2],
        };
        if lp_alpha.is_some() || hp_alpha.is_some() {
            // Bounded 512-sample (~10.6 ms) seek-exact warmup settles filters down to ~20 Hz
            // while running once per chunk instead of per sample (>50x faster).
            const WARMUP: u64 = 512;
            let start = first_pos.saturating_sub(WARMUP);
            for c in 0..2 {
                let s0 = wave_sample_at(wave, start, offset, looping, c);
                f.lp_y[c] = s0;
                f.hp_prev_x[c] = s0;
            }
            for p in start..first_pos {
                for c in 0..2 {
                    let _ = f.step(c, wave_sample_at(wave, p, offset, looping, c));
                }
            }
        }
        f
    }

    #[inline]
    fn step(&mut self, c: usize, mut x: f64) -> f64 {
        if let Some(a) = self.lp_alpha {
            self.lp_y[c] += a * (x - self.lp_y[c]);
            x = self.lp_y[c];
        }
        if let Some(a) = self.hp_alpha {
            self.hp_y[c] = a * (self.hp_y[c] + x - self.hp_prev_x[c]);
            self.hp_prev_x[c] = x;
            x = self.hp_y[c];
        }
        x
    }
}

fn soft_compress(v: f64, amount: f64) -> f64 {
    if amount <= 0.0 {
        return v;
    }
    let norm = v / 32768.0;
    let drive = 1.0 + amount * 2.5;
    let shaped = (norm * drive).tanh() / drive.tanh();
    (norm + amount * (shaped - norm)) * 32768.0
}

#[inline]
fn clip_envelope(clip: &aiv_ir::Clip, rel_pos: u64) -> f64 {
    let len = clip.end.saturating_sub(clip.start);
    if rel_pos >= len {
        return 0.0;
    }
    let mut gain = clip.gain;
    if rel_pos < clip.fade_in {
        gain *= rel_pos as f64 / clip.fade_in as f64;
    }
    let left = len - rel_pos - 1;
    if left < clip.fade_out {
        gain *= left as f64 / clip.fade_out as f64;
    }
    gain
}

#[inline]
fn pan_gains(pan: f64) -> [f64; 2] {
    let p = pan.clamp(-1.0, 1.0);
    [
        (1.0 - p).clamp(0.0, 1.0).sqrt(),
        (1.0 + p).clamp(0.0, 1.0).sqrt(),
    ]
}

/// Soft-knee master true-peak limiter: transparent below -0.9 dBFS, smoothly limits peaks to 0 dBFS.
#[inline]
fn master_limit(v: f64) -> f64 {
    const THRESH: f64 = 29491.2; // 0.90 * 32768
    const HEADROOM: f64 = 32767.0 - THRESH;
    let a = v.abs();
    if a <= THRESH {
        return v;
    }
    let excess = (a - THRESH) / HEADROOM;
    let limited = THRESH + HEADROOM * excess.tanh();
    v.signum() * limited
}

#[allow(clippy::too_many_arguments)]
fn mix_clip_chunk(
    clip: &aiv_ir::Clip,
    wave: &Wave<'_>,
    chunk_start_tick: u64,
    clip_origin_tick: u64,
    region_end_tick: u64,
    movie: &Movie,
    active_scene: Option<&aiv_ir::Scene>,
    mix_buf: &mut [[f64; 2]],
) {
    let reverb = clip.mix.as_ref().map_or(0.0, |m| m.reverb);
    let tail = if reverb > 0.0 { REVERB_MAX_DELAY } else { 0 };
    let abs_start = clip_origin_tick.saturating_add(clip.start);
    let abs_end = clip_origin_tick
        .saturating_add(clip.end)
        .saturating_add(tail)
        .min(region_end_tick);
    let chunk_end = chunk_start_tick.saturating_add(mix_buf.len() as u64);
    if abs_end <= chunk_start_tick || abs_start >= chunk_end {
        return;
    }
    let from_tick = abs_start.max(chunk_start_tick);
    let to_tick = abs_end.min(chunk_end);

    let offset = clip.offset.unwrap_or(0);
    let (pan, looping, lowpass, highpass, compress, duck) = match &clip.mix {
        Some(m) => (m.pan, m.looping, m.lowpass, m.highpass, m.compress, m.duck),
        None => (0.0, false, None, None, 0.0, 0.0),
    };
    let gains = pan_gains(pan);
    let clip_len = clip.end.saturating_sub(clip.start);
    let first_i = from_tick - abs_start;
    let mut filter = ClipFilter::new(wave, first_i, offset, looping, lowpass, highpass);
    let mut duck_scene_idx = if duck > 0.0 && active_scene.is_none() {
        movie.scenes.partition_point(|s| s.end <= from_tick)
    } else {
        0
    };

    for tick in from_tick..to_tick {
        let out_idx = (tick - chunk_start_tick) as usize;
        let i = tick - abs_start;
        let dry_gain = clip_envelope(clip, i);
        let duck_mul = if duck > 0.0 {
            let global_v = voice_activity(&movie.audio, tick);
            let scene_for_tick = if let Some(s) = active_scene {
                Some(s).filter(|s| tick >= s.start && tick < s.end)
            } else {
                while duck_scene_idx < movie.scenes.len()
                    && movie.scenes[duck_scene_idx].end <= tick
                {
                    duck_scene_idx += 1;
                }
                movie.scenes.get(duck_scene_idx).filter(|s| tick >= s.start)
            };
            let scene_v = scene_for_tick
                .map(|s| voice_activity(&s.audio, tick - s.start))
                .unwrap_or(0.0);
            1.0 - duck * global_v.max(scene_v)
        } else {
            1.0
        };

        for (c, &gain_c) in gains.iter().enumerate() {
            let dry = if i < clip_len {
                filter.step(c, wave_sample_at(wave, i, offset, looping, c))
            } else {
                filter.step(c, 0.0)
            };
            let mut s = if reverb > 0.0 {
                let taps = if c == 0 { &REVERB_L } else { &REVERB_R };
                let other = 1 - c;
                let mut wet = 0.0;
                for (k, &(delay, weight)) in taps.iter().enumerate() {
                    if i >= delay {
                        let tap_pos = i - delay;
                        if tap_pos < clip_len {
                            let src_ch = if k % 2 == 0 { c } else { other };
                            let tap_env = clip_envelope(clip, tap_pos);
                            wet += wave_sample_at(wave, tap_pos, offset, looping, src_ch)
                                * weight
                                * tap_env;
                        }
                    }
                }
                dry * (1.0 - 0.35 * reverb) * dry_gain + wet * reverb
            } else {
                dry * dry_gain
            };
            s *= duck_mul;
            if compress > 0.0 {
                s = soft_compress(s, compress);
            }
            mix_buf[out_idx][c] += s * gain_c;
        }
    }
}

/// Fill interleaved stereo samples from any timeline tick, including after seeks.
pub fn mix_into(movie: &Movie, waves: &BTreeMap<String, Wave<'_>>, start: u64, output: &mut [i16]) {
    let frames = output.len() / 2;
    if frames == 0 {
        return;
    }
    let chunk_end = start.saturating_add(frames as u64);
    let mut mix_buf = vec![[0.0f64; 2]; frames];
    let use_limiter = movie
        .audio
        .iter()
        .chain(movie.scenes.iter().flat_map(|s| &s.audio))
        .any(|c| c.mix.as_ref().is_some_and(aiv_ir::Mix::uses_dsp));

    // Movie-level audio clips (can span across scenes).
    for clip in &movie.audio {
        let Some(wave) = waves.get(&clip.asset) else {
            continue;
        };
        mix_clip_chunk(
            clip,
            wave,
            start,
            0,
            movie.duration,
            movie,
            None,
            &mut mix_buf,
        );
    }

    // Scene-level audio clips for all scenes overlapping this chunk.
    let first_scene = movie.scenes.partition_point(|s| s.end <= start);
    for scene in &movie.scenes[first_scene..] {
        if scene.start >= chunk_end {
            break;
        }
        for clip in &scene.audio {
            let Some(wave) = waves.get(&clip.asset) else {
                continue;
            };
            mix_clip_chunk(
                clip,
                wave,
                start,
                scene.start,
                scene.end,
                movie,
                Some(scene),
                &mut mix_buf,
            );
        }
    }

    for (stereo, mix) in output.chunks_exact_mut(2).zip(mix_buf) {
        let (l, r) = if use_limiter {
            (master_limit(mix[0]), master_limit(mix[1]))
        } else {
            (mix[0], mix[1])
        };
        stereo[0] = l.round().clamp(-32768.0, 32767.0) as i16;
        stereo[1] = r.round().clamp(-32768.0, 32767.0) as i16;
    }
}

// Ramp down over 30 ms before speech and recover over 180 ms after it.
fn voice_activity(clips: &[aiv_ir::Clip], tick: u64) -> f64 {
    clips
        .iter()
        .filter(|c| c.gain > 0. && c.mix.as_ref().is_some_and(|m| m.voice))
        .map(|c| {
            if tick < c.start {
                1. - (c.start - tick) as f64 / 1440.
            } else {
                1. - tick.saturating_sub(c.end) as f64 / 8640.
            }
        })
        .fold(0., f64::max)
}
