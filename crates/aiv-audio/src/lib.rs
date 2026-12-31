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

fn filtered_sample(
    wave: &Wave<'_>,
    pos: u64,
    offset: u64,
    looping: bool,
    ch: usize,
    lowpass: Option<f64>,
    highpass: Option<f64>,
) -> f64 {
    if lowpass.is_none() && highpass.is_none() {
        return wave_sample_at(wave, pos, offset, looping, ch);
    }
    // Short bounded deterministic lookback (64 samples @ 48 kHz) preserves exact random seek.
    const WARMUP: u64 = 64;
    let start = pos.saturating_sub(WARMUP);
    let dt = 1.0 / 48000.0;
    let lp_alpha = lowpass.map(|fc| {
        let rc = 1.0 / (std::f64::consts::TAU * fc);
        dt / (rc + dt)
    });
    let hp_alpha = highpass.map(|fc| {
        let rc = 1.0 / (std::f64::consts::TAU * fc);
        rc / (rc + dt)
    });
    let mut lp_y = wave_sample_at(wave, start, offset, looping, ch);
    let mut hp_y = 0.0;
    let mut hp_prev_x = lp_y;
    for p in start..=pos {
        let mut x = wave_sample_at(wave, p, offset, looping, ch);
        if let Some(a) = lp_alpha {
            lp_y += a * (x - lp_y);
            x = lp_y;
        }
        if let Some(a) = hp_alpha {
            hp_y = a * (hp_y + x - hp_prev_x);
            hp_prev_x = x;
            x = hp_y;
        }
        if p == pos {
            return x;
        }
    }
    lp_y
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

fn eval_clip(
    clip: &aiv_ir::Clip,
    wave: &Wave<'_>,
    local: u64,
    activity: f64,
    mix_out: &mut [f64; 2],
) {
    if !(clip.start..clip.end).contains(&local) {
        return;
    }
    let i = local - clip.start;
    let left = clip.end - local - 1;
    let mut gain = clip.gain;
    if i < clip.fade_in {
        gain *= i as f64 / clip.fade_in as f64;
    }
    if left < clip.fade_out {
        gain *= left as f64 / clip.fade_out as f64;
    }
    let offset = clip.offset.unwrap_or(0);
    let mut pan = 0.0;
    let mut looping = false;
    let mut reverb = 0.0;
    let mut lowpass = None;
    let mut highpass = None;
    let mut compress = 0.0;
    if let Some(m) = &clip.mix {
        pan = m.pan;
        looping = m.looping;
        reverb = m.reverb;
        lowpass = m.lowpass;
        highpass = m.highpass;
        compress = m.compress;
        if m.duck > 0. {
            gain *= 1. - m.duck * activity;
        }
    }
    for (c, out_v) in mix_out.iter_mut().enumerate() {
        let mut s = filtered_sample(wave, i, offset, looping, c, lowpass, highpass);
        if reverb > 0.0 {
            let taps = if c == 0 { &REVERB_L } else { &REVERB_R };
            let other = 1 - c;
            let mut wet = 0.0;
            for (k, &(delay, weight)) in taps.iter().enumerate() {
                if i >= delay {
                    let src_ch = if k % 2 == 0 { c } else { other };
                    wet += wave_sample_at(wave, i - delay, offset, looping, src_ch) * weight;
                }
            }
            s = s * (1.0 - 0.35 * reverb) + wet * reverb;
        }
        s *= gain;
        if compress > 0.0 {
            s = soft_compress(s, compress);
        }
        let balance = if c == 0 {
            1. - pan.max(0.)
        } else {
            1. + pan.min(0.)
        };
        *out_v += s * balance;
    }
}

/// Fill interleaved stereo samples from any timeline tick, including after seeks.
pub fn mix_into(movie: &Movie, waves: &BTreeMap<String, Wave<'_>>, start: u64, output: &mut [i16]) {
    let mut scene = movie.scenes.partition_point(|s| s.end <= start);
    for (i, stereo) in output.chunks_exact_mut(2).enumerate() {
        let Some(tick) = start.checked_add(i as u64) else {
            break;
        };
        while scene < movie.scenes.len() && movie.scenes[scene].end <= tick {
            scene += 1;
        }
        let mut mix = [0.; 2];
        let active_scene = movie.scenes.get(scene).filter(|s| tick >= s.start);
        let mut envelope = None;
        let get_activity = |env: &mut Option<f64>| {
            *env.get_or_insert_with(|| {
                let global_v = voice_activity(&movie.audio, tick);
                let scene_v = active_scene
                    .map(|s| voice_activity(&s.audio, tick - s.start))
                    .unwrap_or(0.0);
                global_v.max(scene_v)
            })
        };

        for clip in &movie.audio {
            if !(clip.start..clip.end).contains(&tick) {
                continue;
            }
            let Some(wave) = waves.get(&clip.asset) else {
                continue;
            };
            let act = if clip.mix.as_ref().is_some_and(|m| m.duck > 0.) {
                get_activity(&mut envelope)
            } else {
                0.0
            };
            eval_clip(clip, wave, tick, act, &mut mix);
        }

        if let Some(s) = active_scene {
            let local = tick - s.start;
            for clip in &s.audio {
                if !(clip.start..clip.end).contains(&local) {
                    continue;
                }
                let Some(wave) = waves.get(&clip.asset) else {
                    continue;
                };
                let act = if clip.mix.as_ref().is_some_and(|m| m.duck > 0.) {
                    get_activity(&mut envelope)
                } else {
                    0.0
                };
                eval_clip(clip, wave, local, act, &mut mix);
            }
        }
        for (out, v) in stereo.iter_mut().zip(mix) {
            *out = v.round().clamp(-32768., 32767.) as i16;
        }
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
