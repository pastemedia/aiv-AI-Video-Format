//! Lower scene-local cues to PCM assets, editable clips and caption layers.
use super::*;
use aiv_ir::Mix;

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Preset {
    id: String,
    gain: Option<f64>,
    fade: Option<[f64; 2]>,
    pan: Option<f64>,
    duck: Option<f64>,
}
#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Cue {
    asset: Option<String>,
    sound: Option<String>,
    preset: Option<String>,
    at: Option<f64>,
    beat: Option<f64>,
    every: Option<f64>,
    count: Option<u32>,
    duration: Option<f64>,
    offset: f64,
    gain: Option<f64>,
    fade: Option<[f64; 2]>,
    pan: Option<f64>,
    duck: Option<f64>,
    voice: bool,
    text: Option<String>,
    #[serde(rename = "loop")]
    looping: bool,
}
fn beat_time(beat: f64, bpm: f64) -> Result<f64> {
    ensure!(beat >= 0., "beat must be nonnegative");
    Ok(beat * 60. / bpm)
}
pub(super) fn timing(story: &mut Story) -> Result<()> {
    let bpm = story.bpm.unwrap_or(120.);
    ensure!((20.0..=400.).contains(&bpm), "bpm must be 20 to 400");
    let mut ids = BTreeSet::new();
    ensure!(story.audio_presets.len() <= 64, "maximum 64 audio presets");
    for p in &story.audio_presets {
        ensure!(
            ids.insert(name(Some(&p.id), "", 0)?),
            "duplicate audio preset {}",
            p.id
        );
        ensure!(
            (0.0..=4.).contains(&p.gain.unwrap_or(1.))
                && (-1.0..=1.).contains(&p.pan.unwrap_or(0.))
                && (0.0..=1.).contains(&p.duck.unwrap_or(0.)),
            "invalid audio preset {}",
            p.id
        );
        for f in p.fade.unwrap_or_default() {
            ms(f)?;
        }
    }
    for s in &mut story.scenes {
        for l in &mut s.layers {
            if let Some(b) = l.beat.take() {
                ensure!(l.start.is_none(), "use beat or start");
                l.start = Some(beat_time(b, bpm)?);
            }
        }
    }
    Ok(())
}

pub(super) fn install(story: &Story, assets: &mut Assets) -> Result<BTreeSet<String>> {
    let mut ids = BTreeSet::new();
    for sound in story
        .scenes
        .iter()
        .flat_map(|s| &s.audio)
        .filter_map(|q| q.sound.as_deref())
    {
        let alias = format!("aivFX{sound}");
        if ids.insert(alias.clone()) {
            ensure!(
                !story.art.iter().any(|a| a.id == alias),
                "effect alias conflicts with artwork"
            );
            assets.insert(alias, effect(sound)?);
        }
    }
    Ok(ids)
}

pub(super) fn prepare(
    s: &mut Scene,
    size: [u32; 2],
    presets: &[Preset],
    bpm: f64,
    assets: &mut Assets,
    mut resolve: impl FnMut(&str, &mut Assets) -> Result<()>,
) -> Result<Vec<Layer>> {
    let mut titles = Vec::new();
    let total = ms(s.duration)?;
    let mut clips = 0;
    let mut captions = 0;
    let empty = Preset::default();
    for (index, q) in s.audio.iter().enumerate() {
        let p = match &q.preset {
            Some(id) => presets
                .iter()
                .find(|p| &p.id == id)
                .with_context(|| format!("unknown audio preset {id}"))?,
            None => &empty,
        };
        let count = q.count.unwrap_or(1);
        ensure!(
            (1..=32).contains(&count) && clips + count <= 32,
            "maximum 32 clips per scene"
        );
        clips += count;
        ensure!(
            q.at.is_none() || q.beat.is_none(),
            "audio[{index}] use at or beat"
        );
        let base = match q.beat {
            Some(b) => beat_time(b, bpm)?,
            None => q.at.unwrap_or(0.),
        };
        let step = beat_time(q.every.unwrap_or(1.), bpm)?;
        ensure!(
            ms(step)? > 0 && (count > 1 || q.every.is_none()),
            "every needs positive beat spacing and count > 1"
        );
        let alias = match (&q.asset, &q.sound) {
            (Some(id), None) => {
                resolve(id, assets)?;
                id.clone()
            }
            (None, Some(sound)) => format!("aivFX{sound}"),
            _ => bail!("audio[{index}] choose one asset or sound"),
        };
        let offset = ms(q.offset)?;
        let frames = aiv_audio::parse(&assets[&alias])?.frames();
        ensure!(offset * 48 < frames, "offset outside {alias}");
        let available = frames / 48 - offset;
        let [a, b] = q.fade.or(p.fade).unwrap_or_default();
        let (a, b) = (ms(a)?, ms(b)?);
        let gain = q.gain.or(p.gain).unwrap_or(1.);
        let mix = Mix {
            voice: q.voice || q.text.is_some(),
            looping: q.looping,
            pan: q.pan.or(p.pan).unwrap_or(0.),
            duck: q.duck.or(p.duck).unwrap_or(0.),
        };
        let settings = serde_json::to_string(&mix)?;
        for n in 0..count {
            let start = ms(base + step * f64::from(n))?;
            ensure!(start < total, "audio[{index}] starts outside scene");
            let len = q.duration.map(ms).transpose()?.unwrap_or_else(|| {
                if q.looping {
                    total - start
                } else {
                    available.min(total - start)
                }
            });
            ensure!(
                len > 0 && start + len <= total && (q.looping || len <= available),
                "audio[{index}] duration exceeds scene or WAV"
            );
            let end = start + len;
            writeln!(
                s.tracks,
                "  Clip {alias} from {start}ms to {end}ms offset {offset}ms gain {gain} fade {a}ms {b}ms mix {settings}"
            )?;
            if let Some(text) = &q.text {
                ensure!(
                    !text.trim().is_empty() && text.len() <= 2048,
                    "audio text needs 1–2048 bytes"
                );
                if !s.captions.unwrap_or(true) {
                    continue;
                }
                let mut phrases = Vec::new();
                let mut line = String::new();
                for word in text.split_whitespace() {
                    if !line.is_empty() && line.chars().count() + word.chars().count() >= 36 {
                        phrases.push(std::mem::take(&mut line));
                    }
                    if !line.is_empty() {
                        line.push(' ');
                    }
                    line.push_str(word);
                }
                phrases.push(line);
                let parts = phrases.len() as u64;
                ensure!(
                    captions + phrases.len() <= 128 && len >= parts,
                    "caption budget or duration exceeded"
                );
                for (j, line) in phrases.iter().enumerate() {
                    let j = j as u64;
                    direction::caption(
                        &mut titles,
                        size.map(|v| v as f64 / 2.),
                        "subtitle",
                        captions,
                        line,
                        start + len * j / parts,
                        start + len * (j + 1) / parts,
                    );
                    captions += 1;
                }
            }
        }
    }
    Ok(titles)
}

// Short original, non-musical effects. Emit standard mono PCM16 once at compile time.
fn effect(sound: &str) -> Result<Vec<u8>> {
    let frames: u32 = match sound {
        "click" => 2400,
        "pop" => 7200,
        "whoosh" => 28800,
        "wind" => 96000,
        _ => bail!("use click, pop, whoosh or wind"),
    };
    let mut out = b"RIFF".to_vec();
    out.extend((36 + frames * 2).to_le_bytes());
    out.extend(b"WAVEfmt ");
    for v in [16u32, 65537, 48000, 96000, 1048578] {
        out.extend(v.to_le_bytes());
    }
    out.extend(b"data");
    out.extend((frames * 2).to_le_bytes());
    let mut seed = 73u32;
    let mut low = 0.;
    for i in 0..frames {
        let t = i as f64 / frames as f64;
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let noise = seed as i32 as f64 / 2147483648.;
        low += 0.09 * (noise - low);
        let v = match sound {
            "click" => noise * (1. - t).powi(8),
            "pop" => (std::f64::consts::TAU * (98. * t - 42. * t * t)).sin() * (1. - t).powi(4),
            "whoosh" => low * 2.5 * (std::f64::consts::PI * t).sin().powi(2),
            _ => {
                low * 1.6
                    * (1. + 0.3 * (t * std::f64::consts::TAU).sin())
                    * (t.min(1. - t) * 50.).min(1.)
            }
        };
        out.extend(((v * 18000.) as i16).to_le_bytes());
    }
    Ok(out)
}
