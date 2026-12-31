//! PCM samples and timeline ticks share a 48 kHz clock.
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
    movie.scenes.iter().any(|s| !s.audio.is_empty())
}

pub fn sources<'a>(
    movie: &Movie,
    assets: &'a BTreeMap<String, Vec<u8>>,
) -> Result<BTreeMap<String, Wave<'a>>> {
    let mut waves = BTreeMap::new();
    for clip in movie.scenes.iter().flat_map(|s| &s.audio) {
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
        if let Some(s) = movie.scenes.get(scene)
            && tick >= s.start
        {
            let local = tick - s.start;
            // A stateless envelope keeps playback, export and random seeks identical.
            let mut envelope = None;
            for clip in &s.audio {
                if !(clip.start..clip.end).contains(&local) {
                    continue;
                }
                let Some(wave) = waves.get(&clip.asset) else {
                    continue;
                };
                let i = local - clip.start;
                let left = clip.end - local - 1;
                let mut gain = clip.gain;
                if i < clip.fade_in {
                    gain *= i as f64 / clip.fade_in as f64
                }
                if left < clip.fade_out {
                    gain *= left as f64 / clip.fade_out as f64
                }
                let offset = clip.offset.unwrap_or(0);
                let mut pos = i;
                let mut pan = 0.;
                if let Some(m) = &clip.mix {
                    pan = m.pan;
                    if m.looping {
                        pos %= wave.frames() - offset;
                    }
                    if m.duck > 0. {
                        let activity =
                            *envelope.get_or_insert_with(|| voice_activity(&s.audio, local));
                        gain *= 1. - m.duck * activity;
                    }
                }
                for (c, v) in mix.iter_mut().enumerate() {
                    let balance = if c == 0 {
                        1. - pan.max(0.)
                    } else {
                        1. + pan.min(0.)
                    };
                    *v += wave.sample((pos + offset) as usize, c) * gain * balance;
                }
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
