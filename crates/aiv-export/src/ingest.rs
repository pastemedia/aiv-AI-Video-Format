//! Authoring-time generative media ingestion bridge.
//!
//! Normalizes external AI-generated voiceovers (MP3/M4A/WAV -> 48 kHz PCM16 WAV),
//! parses `.srt` / `.vtt` / Whisper / ElevenLabs word-timestamp captions into
//! timed Omega AIV layers, slices & auto-keys AI-generated sprite sheets into
//! lossless RGBA `.aivcel` flipbooks, and stamps cryptographic `PROV` provenance
//! metadata—keeping final `.aiv` containers 100% inert and offline at playback.
use aiv_container::hash;
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

#[derive(Clone, Debug)]
pub struct TimedCue {
    pub start: f64,
    pub end: f64,
    pub text: String,
}

#[derive(Clone, Debug)]
pub struct VoiceIngestOptions {
    pub alias: String,
    pub speaker: Option<String>,
    pub captions: Option<PathBuf>,
    pub generator: Option<String>,
    pub model: Option<String>,
    pub prompt: Option<String>,
    pub canvas: [u32; 2],
}

#[derive(Clone, Debug)]
pub struct SheetIngestOptions {
    pub alias: String,
    pub cols: u32,
    pub rows: u32,
    pub fps: [u32; 2],
    pub looping: bool,
    pub chroma_key: Option<[u8; 3]>,
    pub auto_key: bool,
    pub tolerance: u8,
    pub frame_limit: Option<usize>,
    pub generator: Option<String>,
    pub model: Option<String>,
    pub prompt: Option<String>,
}

fn parse_timestamp(raw: &str) -> Result<f64> {
    let clean = raw.trim().replace(',', ".");
    let parts: Vec<&str> = clean.split(':').collect();
    let sec = match parts.as_slice() {
        [h, m, s] => h.parse::<f64>()? * 3600.0 + m.parse::<f64>()? * 60.0 + s.parse::<f64>()?,
        [m, s] => m.parse::<f64>()? * 60.0 + s.parse::<f64>()?,
        [s] => s.parse::<f64>()?,
        _ => bail!("invalid caption timestamp '{raw}'"),
    };
    ensure!(sec.is_finite() && sec >= 0.0, "negative caption timestamp");
    Ok((sec * 1000.0).round() / 1000.0)
}

/// Parse `.srt`, `.vtt`, or Whisper/ElevenLabs JSON (`segments`, `words`, or bare array)
/// into clean timed caption phrases.
pub fn parse_captions(path: &Path) -> Result<Vec<TimedCue>> {
    let raw = fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    if trimmed.starts_with('{') || trimmed.starts_with('[') {
        return parse_json_captions(trimmed);
    }
    parse_srt_vtt(trimmed)
}

fn parse_srt_vtt(text: &str) -> Result<Vec<TimedCue>> {
    let mut cues = Vec::new();
    let lines: Vec<&str> = text.lines().collect();
    let mut i = 0usize;
    while i < lines.len() {
        let line = lines[i].trim();
        if let Some((left, right)) = line.split_once("-->") {
            let start = parse_timestamp(left)?;
            let end_token = right.split_whitespace().next().unwrap_or(right);
            let end = parse_timestamp(end_token)?;
            i += 1;
            let mut body = Vec::new();
            while i < lines.len() && !lines[i].trim().is_empty() {
                body.push(lines[i].trim());
                i += 1;
            }
            let joined = body.join(" ").trim().to_owned();
            if !joined.is_empty() && end > start {
                cues.push(TimedCue {
                    start,
                    end,
                    text: joined,
                });
            }
        } else {
            i += 1;
        }
    }
    Ok(cues)
}

fn group_words(words: &[TimedCue]) -> Vec<TimedCue> {
    let mut out = Vec::new();
    let mut buf = String::new();
    let mut seg_start = 0.0;
    let mut seg_end = 0.0;
    for w in words {
        let token = w.text.trim();
        if token.is_empty() {
            continue;
        }
        let pause = !buf.is_empty() && (w.start - seg_end) > 0.65;
        let too_long =
            !buf.is_empty() && (buf.len() + 1 + token.len() > 42 || (w.end - seg_start) > 3.5);
        if pause || too_long {
            out.push(TimedCue {
                start: seg_start,
                end: seg_end.max(seg_start + 0.1),
                text: buf.trim().to_owned(),
            });
            buf.clear();
        }
        if buf.is_empty() {
            seg_start = w.start;
            buf.push_str(token);
        } else {
            buf.push(' ');
            buf.push_str(token);
        }
        seg_end = w.end;
        if token.ends_with(['.', '!', '?']) && buf.len() >= 16 {
            out.push(TimedCue {
                start: seg_start,
                end: seg_end.max(seg_start + 0.1),
                text: buf.trim().to_owned(),
            });
            buf.clear();
        }
    }
    if !buf.is_empty() {
        out.push(TimedCue {
            start: seg_start,
            end: seg_end.max(seg_start + 0.1),
            text: buf.trim().to_owned(),
        });
    }
    out
}

fn parse_json_captions(raw: &str) -> Result<Vec<TimedCue>> {
    let v: Value = serde_json::from_str(raw).context("parse caption JSON")?;
    let mut is_words = false;
    let items = if let Some(arr) = v.as_array() {
        is_words = arr.first().is_some_and(|x| x.get("word").is_some());
        arr.clone()
    } else if let Some(arr) = v.get("segments").and_then(Value::as_array) {
        arr.clone()
    } else if let Some(arr) = v.get("words").and_then(Value::as_array) {
        is_words = true;
        arr.clone()
    } else {
        bail!("caption JSON must be an array or contain `segments` or `words`");
    };

    let mut parsed = Vec::new();
    for item in &items {
        let text = item
            .get("text")
            .or_else(|| item.get("word"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_owned();
        let start = item
            .get("start")
            .or_else(|| item.get("start_time"))
            .and_then(Value::as_f64)
            .context("caption entry missing numeric `start`")?;
        let end = item
            .get("end")
            .or_else(|| item.get("end_time"))
            .and_then(Value::as_f64)
            .unwrap_or(start + 0.3);
        if !text.is_empty() && end > start {
            parsed.push(TimedCue {
                start: (start * 1000.0).round() / 1000.0,
                end: (end * 1000.0).round() / 1000.0,
                text,
            });
        }
    }
    if is_words {
        Ok(group_words(&parsed))
    } else {
        Ok(parsed)
    }
}

/// Normalize an external audio clip (WAV/MP3/M4A/OGG/FLAC) into Omega AIV's
/// 48 kHz 16-bit PCM WAV format, parse optional captions/word timestamps, and
/// return ready-to-embed storyboard fragments + `PROV` provenance JSON.
pub fn ingest_voice(src: &Path, out_wav: &Path, opts: &VoiceIngestOptions) -> Result<Value> {
    let alias = aiv_language_id(&opts.alias)?;
    let raw = fs::read(src).with_context(|| format!("read {}", src.display()))?;
    let src_sha = hash(&raw);

    if let Some(parent) = out_wav.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }

    let wav_bytes = if raw.starts_with(b"RIFF") && aiv_audio::parse(&raw).is_ok() {
        fs::write(out_wav, &raw)?;
        raw
    } else {
        let status = Command::new("ffmpeg")
            .args(["-v", "error", "-nostdin", "-y", "-i"])
            .arg(src)
            .args([
                "-vn",
                "-ar",
                "48000",
                "-ac",
                "2",
                "-sample_fmt",
                "s16",
                "-f",
                "wav",
            ])
            .arg(out_wav)
            .status()
            .context("Install FFmpeg on PATH to normalize non-WAV audio")?;
        ensure!(status.success(), "ffmpeg failed to normalize voice audio");
        fs::read(out_wav)?
    };

    let parsed_wav = aiv_audio::parse(&wav_bytes).context("validate normalized 48kHz PCM16 WAV")?;
    let duration_sec = (parsed_wav.frames() as f64 / 48_000.0 * 1000.0).round() / 1000.0;
    let out_sha = hash(&wav_bytes);

    let cues = match &opts.captions {
        Some(p) => parse_captions(p)?,
        None => Vec::new(),
    };

    let [cw, ch] = opts.canvas;
    let caption_y = (f64::from(ch) * 0.88).round();
    let caption_x = (f64::from(cw) * 0.5).round();
    let caption_layers: Vec<Value> = cues
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let span = (c.end - c.start).max(0.1);
            let fade = (span * 0.15).min(0.18);
            json!({
                "id": format!("{alias}_cap_{}", i + 1),
                "kind": "text",
                "text": c.text,
                "center": [caption_x, caption_y],
                "font": 30,
                "color": "#FFF6DC",
                "depth": 80,
                "start": c.start,
                "end": c.end.min(duration_sec).max(c.start + 0.05),
                "fade": [((fade * 100.0).round() / 100.0), ((fade * 100.0).round() / 100.0)],
                "shadow": {"offset": [0, 2], "blur": 6, "color": "#0A0C16", "opacity": 0.85},
                "typography": {"align": "center"}
            })
        })
        .collect();

    let audio_cue = json!({
        "asset": alias,
        "at": 0.0,
        "duration": duration_sec,
        "gain": 1.0,
        "voice": true,
    });

    let dialogue_entry = opts.speaker.as_ref().map(|sp| {
        let transcript = cues
            .iter()
            .map(|c| c.text.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        json!({
            "speaker": sp,
            "voice": alias,
            "text": if transcript.is_empty() { "..." } else { &transcript },
        })
    });

    let provenance = build_provenance_entry(
        &alias,
        "audio/wav",
        &src_sha,
        &out_sha,
        wav_bytes.len(),
        opts.generator.as_deref(),
        opts.model.as_deref(),
        opts.prompt.as_deref(),
    );

    Ok(json!({
        "ok": true,
        "alias": alias,
        "out": out_wav.display().to_string(),
        "duration_sec": duration_sec,
        "bytes": wav_bytes.len(),
        "sha256": out_sha,
        "captions_count": cues.len(),
        "audio_cue": audio_cue,
        "caption_layers": caption_layers,
        "dialogue": dialogue_entry,
        "provenance": provenance,
    }))
}

fn detect_corner_key(png_bytes: &[u8]) -> Result<Option<[u8; 3]>> {
    let pix = tiny_skia::Pixmap::decode_png(png_bytes).context("decode PNG for auto-key")?;
    let (w, h) = (pix.width(), pix.height());
    if w < 2 || h < 2 {
        return Ok(None);
    }
    let coords = [(0, 0), (w - 1, 0), (0, h - 1), (w - 1, h - 1)];
    let mut samples = Vec::with_capacity(4);
    for (x, y) in coords {
        let p = pix.pixel(x, y).context("corner pixel")?;
        if p.alpha() < 240 {
            // Already has transparent corners — no chroma keying needed!
            return Ok(None);
        }
        samples.push([p.red(), p.green(), p.blue()]);
    }
    let base = samples[0];
    for s in &samples[1..] {
        let dr = i32::from(s[0]) - i32::from(base[0]);
        let dg = i32::from(s[1]) - i32::from(base[1]);
        let db = i32::from(s[2]) - i32::from(base[2]);
        if dr * dr + dg * dg + db * db > 25 * 25 {
            return Ok(None);
        }
    }
    Ok(Some(base))
}

/// Convert an external AI-generated sprite sheet (PNG/JPG/WebP) into a lossless
/// RGBA `.aivcel` flipbook with optional automatic corner chroma-key matting and
/// `PROV` provenance metadata.
pub fn ingest_sheet(src: &Path, out_cel: &Path, opts: &SheetIngestOptions) -> Result<Value> {
    let alias = aiv_language_id(&opts.alias)?;
    let raw = fs::read(src).with_context(|| format!("read {}", src.display()))?;
    let src_sha = hash(&raw);

    let png_bytes = if aiv_assets::is_png(&raw) {
        raw
    } else {
        let tmp = tempfile::Builder::new().suffix(".png").tempfile()?;
        let status = Command::new("ffmpeg")
            .args(["-v", "error", "-nostdin", "-y", "-i"])
            .arg(src)
            .args(["-frames:v", "1", "-pix_fmt", "rgba"])
            .arg(tmp.path())
            .status()
            .context("Install FFmpeg on PATH to convert non-PNG sprite sheets")?;
        ensure!(
            status.success(),
            "ffmpeg failed to convert sprite sheet to PNG"
        );
        fs::read(tmp.path())?
    };

    let detected_key = if let Some(rgb) = opts.chroma_key {
        Some(rgb)
    } else if opts.auto_key {
        detect_corner_key(&png_bytes)?
    } else {
        None
    };
    let chroma = detected_key.map(|rgb| (rgb, opts.tolerance));
    let cel_bytes = aiv_assets::cel::encode_sprite_sheet(
        &png_bytes,
        opts.cols,
        opts.rows,
        opts.fps,
        opts.looping,
        chroma,
        opts.frame_limit,
    )?;

    if let Some(parent) = out_cel.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }
    fs::write(out_cel, &cel_bytes)?;
    let info = aiv_assets::cel::inspect(&cel_bytes)?;
    let out_sha = hash(&cel_bytes);

    let layer_snippet = json!({
        "id": alias,
        "kind": "image",
        "asset": alias,
        "center": [640, 360],
        "size": info.size,
        "depth": 30,
    });

    let provenance = build_provenance_entry(
        &alias,
        "video/x-aiv-cel",
        &src_sha,
        &out_sha,
        cel_bytes.len(),
        opts.generator.as_deref(),
        opts.model.as_deref(),
        opts.prompt.as_deref(),
    );

    Ok(json!({
        "ok": true,
        "alias": alias,
        "out": out_cel.display().to_string(),
        "size": info.size,
        "frames": info.frames,
        "fps": info.fps,
        "loop": info.looping,
        "keyed_color": detected_key.map(|[r, g, b]| format!("#{r:02X}{g:02X}{b:02X}")),
        "bytes": cel_bytes.len(),
        "sha256": out_sha,
        "layer": layer_snippet,
        "provenance": provenance,
    }))
}

#[allow(clippy::too_many_arguments)]
fn build_provenance_entry(
    alias: &str,
    mime: &str,
    source_sha256: &str,
    baked_sha256: &str,
    bytes: usize,
    generator: Option<&str>,
    model: Option<&str>,
    prompt: Option<&str>,
) -> Value {
    let mut entry = json!({
        "alias": alias,
        "mime": mime,
        "source_sha256": source_sha256,
        "baked_sha256": baked_sha256,
        "bytes": bytes,
    });
    if let Some(g) = generator {
        entry["generator"] = json!(g);
    }
    if let Some(m) = model {
        entry["model"] = json!(m);
    }
    if let Some(p) = prompt {
        entry["prompt_sha256"] = json!(hash(p.as_bytes()));
    }
    json!({
        "schema": "omega-aiv-provenance/1",
        "tool": format!("aiv {}", env!("CARGO_PKG_VERSION")),
        "inert_offline_playback": true,
        "assets": [entry],
    })
}

/// Build a consolidated, validated `PROV` provenance manifest for a list of local assets.
pub fn build_provenance_manifest(
    files: &[PathBuf],
    generator: Option<&str>,
    model: Option<&str>,
    prompt: Option<&str>,
) -> Result<Value> {
    let mut entries = Vec::with_capacity(files.len());
    for path in files {
        let data = fs::read(path).with_context(|| format!("read {}", path.display()))?;
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("asset")
            .to_owned();
        entries.push(json!({
            "file": name,
            "sha256": hash(&data),
            "bytes": data.len(),
        }));
    }
    let mut doc = json!({
        "schema": "omega-aiv-provenance/1",
        "tool": format!("aiv {}", env!("CARGO_PKG_VERSION")),
        "inert_offline_playback": true,
        "assets": entries,
    });
    if let Some(g) = generator {
        doc["generator"] = json!(g);
    }
    if let Some(m) = model {
        doc["model"] = json!(m);
    }
    if let Some(p) = prompt {
        doc["prompt_sha256"] = json!(hash(p.as_bytes()));
    }
    let raw = serde_json::to_vec(&doc)?;
    aiv_compiler::validate_optional("PROV", &raw)?;
    Ok(doc)
}

fn aiv_language_id(s: &str) -> Result<String> {
    ensure!(
        !s.is_empty()
            && s.len() <= 64
            && s.as_bytes()[0].is_ascii_alphabetic()
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-'),
        "invalid alias '{s}': start with ASCII letter, use letters/digits/_/- (max 64 bytes)"
    );
    Ok(s.to_owned())
}
