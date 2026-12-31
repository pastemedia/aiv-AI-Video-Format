//! Pro NLE timeline exporters: Apple/Resolve/Premiere FCPXML 1.10 (`.fcpxml`)
//! and Pixar/ASWF OpenTimelineIO (`.otio`).
//!
//! Exports scene cuts, transitions, title/dialogue markers, and separated audio
//! stems (movie score + scene dialogue/SFX) alongside optional rendered local media
//! so Omega AIV projects hand off cleanly to Final Cut Pro, DaVinci Resolve,
//! Adobe Premiere Pro, and OTIO studio pipelines.
use aiv_compiler::Project;
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fmt::Write as _,
    fs,
    path::{Path, PathBuf},
};

const TICKS: f64 = 48_000.0;

#[derive(Clone, Debug)]
pub struct NleOptions {
    /// Render master MP4 and extract embedded WAV stems into `<stem>_media/`.
    pub render_media: bool,
    /// Optional output video size override (defaults to movie canvas size).
    pub size: Option<[u32; 2]>,
}

impl Default for NleOptions {
    fn default() -> Self {
        Self {
            render_media: true,
            size: None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct NleExportResult {
    pub timeline: PathBuf,
    pub media_dir: Option<PathBuf>,
    pub video_media: Option<PathBuf>,
    pub audio_stems: Vec<PathBuf>,
    pub scenes: usize,
    pub audio_clips: usize,
}

fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

fn file_url(path: &Path) -> String {
    let s = path.to_string_lossy().replace('\\', "/");
    let mut encoded = String::with_capacity(s.len() + 8);
    encoded.push_str("file://");
    if !s.starts_with('/') {
        encoded.push('/');
    }
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' | b':' => {
                encoded.push(b as char);
            }
            _ => {
                let _ = write!(encoded, "%{b:02X}");
            }
        }
    }
    encoded
}

fn ticks_to_frames(ticks: u64, fps: [u32; 2]) -> u64 {
    let [num, den] = fps;
    ((ticks as f64 * f64::from(num)) / (TICKS * f64::from(den.max(1)))).round() as u64
}

fn fcpx_time(frames: u64, fps: [u32; 2]) -> String {
    if frames == 0 {
        return "0s".to_owned();
    }
    let [num, den] = fps;
    format!("{}/{num}s", frames.saturating_mul(u64::from(den.max(1))))
}

fn gain_to_db(gain: f64) -> f64 {
    if gain <= 1e-4 {
        -96.0
    } else {
        (20.0 * gain.log10() * 100.0).round() / 100.0
    }
}

struct PreparedMedia {
    media_dir: Option<PathBuf>,
    video_src: String,
    audio_map: BTreeMap<String, (String, u64, usize)>,
    video_media: Option<PathBuf>,
    audio_stems: Vec<PathBuf>,
}

fn prepare_media(p: &Project, out: &Path, opts: &NleOptions) -> Result<PreparedMedia> {
    let stem = out
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("timeline");
    let parent = out
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let media_dir = parent.join(format!("{stem}_media"));
    let video_rel = format!("{stem}_media/{stem}.mp4");
    let video_path = media_dir.join(format!("{stem}.mp4"));

    let mut audio_map: BTreeMap<String, (String, u64, usize)> = BTreeMap::new();
    let mut audio_stems = Vec::new();

    if opts.render_media {
        fs::create_dir_all(&media_dir)?;
        let size = opts.size.unwrap_or(p.movie.size);
        if video_path.exists() {
            fs::remove_file(&video_path)?;
        }
        super::video(p, size, &video_path, |_| Ok(()))
            .context("render master MP4 for NLE timeline")?;
        let created_video = Some(video_path.clone());

        // Extract every embedded WAV stem so NLE audio lanes link to lossless 48kHz files.
        for (alias, bytes) in &p.assets {
            if bytes.starts_with(b"RIFF") {
                let wav_path = media_dir.join(format!("{alias}.wav"));
                fs::write(&wav_path, bytes)?;
                let wave = aiv_audio::parse(bytes)?;
                let abs = fs::canonicalize(&wav_path).unwrap_or_else(|_| wav_path.clone());
                audio_map.insert(
                    alias.clone(),
                    (file_url(&abs), wave.frames(), wave.channels),
                );
                audio_stems.push(wav_path);
            }
        }
        // Also export a full mixed master WAV stem when audio is present.
        if aiv_audio::has_audio(&p.movie) {
            let mix_path = media_dir.join(format!("{stem}_mix.wav"));
            let mut f = fs::File::create(&mix_path)?;
            aiv_audio::write_wav(&p.movie, &p.assets, &mut f)?;
            audio_stems.push(mix_path);
        }
        let abs_v = fs::canonicalize(&video_path).unwrap_or(video_path);
        Ok(PreparedMedia {
            media_dir: Some(media_dir),
            video_src: file_url(&abs_v),
            audio_map,
            video_media: created_video,
            audio_stems,
        })
    } else {
        for (alias, bytes) in &p.assets {
            if bytes.starts_with(b"RIFF") {
                let wave = aiv_audio::parse(bytes)?;
                audio_map.insert(
                    alias.clone(),
                    (
                        format!("{stem}_media/{alias}.wav"),
                        wave.frames(),
                        wave.channels,
                    ),
                );
            }
        }
        Ok(PreparedMedia {
            media_dir: None,
            video_src: video_rel,
            audio_map,
            video_media: None,
            audio_stems,
        })
    }
}

/// Export an Omega AIV project to Apple / DaVinci Resolve / Premiere FCPXML 1.10 (`.fcpxml`).
pub fn export_fcpxml(p: &Project, out: &Path, opts: &NleOptions) -> Result<NleExportResult> {
    ensure!(!p.movie.scenes.is_empty(), "movie has no scenes");
    let [w, h] = opts.size.unwrap_or(p.movie.size);
    let fps = p.movie.fps;
    let total_frames = p.movie.frames().max(1);
    let total_dur = fcpx_time(total_frames, fps);
    let frame_dur = fcpx_time(1, fps);
    let PreparedMedia {
        media_dir,
        video_src,
        audio_map,
        video_media,
        audio_stems,
    } = prepare_media(p, out, opts)?;

    let mut xml = String::with_capacity(4096);
    writeln!(xml, "<?xml version=\"1.0\" encoding=\"UTF-8\"?>")?;
    writeln!(xml, "<!DOCTYPE fcpxml>")?;
    writeln!(xml, "<fcpxml version=\"1.10\">")?;
    writeln!(xml, "  <resources>")?;
    writeln!(
        xml,
        "    <format id=\"r1\" name=\"FFVideoFormat{}p{}\" frameDuration=\"{}\" width=\"{w}\" height=\"{h}\" colorSpace=\"1-1-1 (Rec. 709)\"/>",
        h,
        (f64::from(fps[0]) / f64::from(fps[1].max(1))).round() as u32,
        frame_dur
    )?;
    let has_audio = if aiv_audio::has_audio(&p.movie) {
        "1"
    } else {
        "0"
    };
    writeln!(
        xml,
        "    <asset id=\"r2\" name=\"{}\" start=\"0s\" duration=\"{total_dur}\" hasVideo=\"1\" format=\"r1\" hasAudio=\"{has_audio}\" audioSources=\"{has_audio}\" audioChannels=\"2\" audioRate=\"48000\">",
        xml_escape(&p.movie.title)
    )?;
    writeln!(
        xml,
        "      <media-rep kind=\"original-media\" src=\"{}\"/>",
        xml_escape(&video_src)
    )?;
    writeln!(xml, "    </asset>")?;

    let mut audio_res_ids: BTreeMap<String, String> = BTreeMap::new();
    for (idx, (alias, (src_url, wav_ticks, channels))) in audio_map.iter().enumerate() {
        let rid = format!("r{}", idx + 3);
        let dur_str = format!("{}/48000s", (*wav_ticks).max(1));
        writeln!(
            xml,
            "    <asset id=\"{rid}\" name=\"{}\" start=\"0s\" duration=\"{dur_str}\" hasAudio=\"1\" audioSources=\"1\" audioChannels=\"{channels}\" audioRate=\"48000\">",
            xml_escape(alias)
        )?;
        writeln!(
            xml,
            "      <media-rep kind=\"original-media\" src=\"{}\"/>",
            xml_escape(src_url)
        )?;
        writeln!(xml, "    </asset>")?;
        audio_res_ids.insert(alias.clone(), rid);
    }
    writeln!(xml, "  </resources>")?;

    let title_esc = xml_escape(&p.movie.title);
    writeln!(xml, "  <library>")?;
    writeln!(xml, "    <event name=\"{title_esc}\">")?;
    writeln!(xml, "      <project name=\"{title_esc}\">")?;
    writeln!(
        xml,
        "        <sequence format=\"r1\" duration=\"{total_dur}\" tcStart=\"0s\" tcFormat=\"NDF\" audioLayout=\"stereo\" audioRate=\"48k\">"
    )?;
    writeln!(xml, "          <spine>")?;

    // Map each movie-wide audio clip to the scene containing its start tick (falling back to scene 0).
    let mut movie_audio_by_scene: BTreeMap<usize, Vec<(usize, &aiv_ir::Clip)>> = BTreeMap::new();
    for (mi, clip) in p.movie.audio.iter().enumerate() {
        let host_scene = p
            .movie
            .scenes
            .iter()
            .position(|s| clip.start >= s.start && clip.start < s.end)
            .unwrap_or(0);
        movie_audio_by_scene
            .entry(host_scene)
            .or_default()
            .push((mi, clip));
    }

    let mut audio_clip_count = 0usize;
    for (si, scene) in p.movie.scenes.iter().enumerate() {
        let s_frame = ticks_to_frames(scene.start, fps);
        let e_frame = ticks_to_frames(scene.end, fps).max(s_frame + 1);
        let dur_f = e_frame - s_frame;

        if si > 0
            && let Some(tr) = &scene.transition
        {
            let tr_f = ticks_to_frames(tr.duration, fps).clamp(1, dur_f);
            let half = tr_f / 2;
            let tr_off = s_frame.saturating_sub(half);
            writeln!(
                xml,
                "            <transition name=\"{}\" offset=\"{}\" duration=\"{}\"/>",
                xml_escape(&tr.kind),
                fcpx_time(tr_off, fps),
                fcpx_time(tr_f, fps)
            )?;
        }

        let offset_str = fcpx_time(s_frame, fps);
        let dur_str = fcpx_time(dur_f, fps);
        writeln!(
            xml,
            "            <asset-clip ref=\"r2\" name=\"{}\" offset=\"{offset_str}\" start=\"{offset_str}\" duration=\"{dur_str}\" format=\"r1\" tcFormat=\"NDF\">",
            xml_escape(&scene.id)
        )?;

        // Emit text nodes as NLE markers for titles / subtitles / dialogue reference.
        for node in &scene.nodes {
            if let aiv_ir::Shape::Text { value, .. } = &node.shape {
                let m_tick = scene.start + node.span.as_ref().map_or(0, |sp| sp.start);
                let m_frame = ticks_to_frames(m_tick, fps);
                let clean = value.replace('\n', " / ");
                writeln!(
                    xml,
                    "              <marker start=\"{}\" duration=\"{frame_dur}\" value=\"{}: {}\"/>",
                    fcpx_time(m_frame, fps),
                    xml_escape(&node.id),
                    xml_escape(&clean)
                )?;
            }
        }

        // Attach scene-local audio clips on negative audio lanes.
        for (ci, clip) in scene.audio.iter().enumerate() {
            if let Some(rid) = audio_res_ids.get(&clip.asset) {
                let c_start = ticks_to_frames(scene.start + clip.start, fps);
                let c_dur = ticks_to_frames(clip.end.saturating_sub(clip.start), fps).max(1);
                let src_off = ticks_to_frames(clip.offset.unwrap_or(0), fps);
                let lane = -(ci as i32 + 1);
                writeln!(
                    xml,
                    "              <asset-clip ref=\"{rid}\" lane=\"{lane}\" name=\"{}\" offset=\"{}\" start=\"{}\" duration=\"{}\" role=\"dialogue\">",
                    xml_escape(&clip.asset),
                    fcpx_time(c_start, fps),
                    fcpx_time(src_off, fps),
                    fcpx_time(c_dur, fps),
                )?;
                writeln!(
                    xml,
                    "                <adjust-volume amount=\"{:.2}dB\"/>",
                    gain_to_db(clip.gain)
                )?;
                writeln!(xml, "              </asset-clip>")?;
                audio_clip_count += 1;
            }
        }

        // Attach movie-wide audio stems anchored at this scene on deep negative lanes.
        if let Some(clips) = movie_audio_by_scene.get(&si) {
            for &(mi, clip) in clips {
                if let Some(rid) = audio_res_ids.get(&clip.asset) {
                    let c_start = ticks_to_frames(clip.start, fps);
                    let c_dur = ticks_to_frames(clip.end.saturating_sub(clip.start), fps).max(1);
                    let src_off = ticks_to_frames(clip.offset.unwrap_or(0), fps);
                    let lane = -(mi as i32 + 10);
                    writeln!(
                        xml,
                        "              <asset-clip ref=\"{rid}\" lane=\"{lane}\" name=\"{}\" offset=\"{}\" start=\"{}\" duration=\"{}\" role=\"music\">",
                        xml_escape(&clip.asset),
                        fcpx_time(c_start, fps),
                        fcpx_time(src_off, fps),
                        fcpx_time(c_dur, fps),
                    )?;
                    writeln!(
                        xml,
                        "                <adjust-volume amount=\"{:.2}dB\"/>",
                        gain_to_db(clip.gain)
                    )?;
                    writeln!(xml, "              </asset-clip>")?;
                    audio_clip_count += 1;
                }
            }
        }

        writeln!(xml, "            </asset-clip>")?;
    }

    writeln!(xml, "          </spine>")?;
    writeln!(xml, "        </sequence>")?;
    writeln!(xml, "      </project>")?;
    writeln!(xml, "    </event>")?;
    writeln!(xml, "  </library>")?;
    writeln!(xml, "</fcpxml>")?;

    fs::write(out, xml.as_bytes()).context("write FCPXML")?;
    Ok(NleExportResult {
        timeline: out.to_path_buf(),
        media_dir,
        video_media,
        audio_stems,
        scenes: p.movie.scenes.len(),
        audio_clips: audio_clip_count,
    })
}

fn otio_time(value: f64, rate: f64) -> Value {
    json!({
        "OTIO_SCHEMA": "RationalTime.1",
        "value": value,
        "rate": rate,
    })
}

fn otio_range(start: f64, duration: f64, rate: f64) -> Value {
    json!({
        "OTIO_SCHEMA": "TimeRange.1",
        "start_time": otio_time(start, rate),
        "duration": otio_time(duration, rate),
    })
}

fn otio_clip_audio(
    clip: &aiv_ir::Clip,
    timeline_offset_ticks: u64,
    audio_map: &BTreeMap<String, (String, u64, usize)>,
) -> Value {
    let dur_ticks = clip.end.saturating_sub(clip.start).max(1) as f64;
    let src_start = clip.offset.unwrap_or(0) as f64;
    let (target_url, avail_ticks, _) = audio_map
        .get(&clip.asset)
        .cloned()
        .unwrap_or_else(|| (format!("{}.wav", clip.asset), clip.end.max(1), 2));
    let mut meta = json!({
        "gain": clip.gain,
        "gain_db": gain_to_db(clip.gain),
        "fade_in_sec": clip.fade_in as f64 / TICKS,
        "fade_out_sec": clip.fade_out as f64 / TICKS,
        "timeline_start_sec": timeline_offset_ticks as f64 / TICKS,
    });
    if let Some(m) = &clip.mix {
        meta["mix"] = serde_json::to_value(m).unwrap_or(Value::Null);
    }
    json!({
        "OTIO_SCHEMA": "Clip.1",
        "name": clip.asset,
        "metadata": {"omega_aiv": meta},
        "source_range": otio_range(src_start, dur_ticks, TICKS),
        "media_reference": {
            "OTIO_SCHEMA": "ExternalReference.1",
            "name": clip.asset,
            "target_url": target_url,
            "available_range": otio_range(0.0, avail_ticks.max(1) as f64, TICKS),
        },
        "effects": [],
        "markers": [],
    })
}

/// Pack timed audio clips into the minimum number of non-overlapping OTIO tracks so
/// simultaneous clips preserve exact timeline synchronization.
fn pack_otio_audio_lanes(
    mut clips: Vec<(u64, &aiv_ir::Clip)>,
    audio_map: &BTreeMap<String, (String, u64, usize)>,
    base_label: &str,
    track_index_start: usize,
) -> (Vec<Value>, usize) {
    clips.sort_by_key(|(start, _)| *start);
    let mut lanes: Vec<(u64, Vec<Value>)> = Vec::new();
    let mut count = 0usize;
    for (abs_start, clip) in clips {
        let dur = clip.end.saturating_sub(clip.start).max(1);
        let lane_idx = lanes
            .iter()
            .position(|(cursor, _)| *cursor <= abs_start)
            .unwrap_or_else(|| {
                lanes.push((0, Vec::new()));
                lanes.len() - 1
            });
        let (cursor, children) = &mut lanes[lane_idx];
        if abs_start > *cursor {
            children.push(json!({
                "OTIO_SCHEMA": "Gap.1",
                "name": "gap",
                "source_range": otio_range(0.0, (abs_start - *cursor) as f64, TICKS),
            }));
        }
        children.push(otio_clip_audio(clip, abs_start, audio_map));
        *cursor = abs_start.saturating_add(dur);
        count += 1;
    }
    let multi = lanes.len() > 1;
    let built = lanes
        .into_iter()
        .enumerate()
        .map(|(i, (_, children))| {
            let num = track_index_start + i;
            let name = if multi {
                format!("A{num} - {base_label} #{}", i + 1)
            } else {
                format!("A{num} - {base_label}")
            };
            json!({
                "OTIO_SCHEMA": "Track.1",
                "name": name,
                "kind": "Audio",
                "metadata": {},
                "children": children,
                "effects": [],
                "markers": [],
            })
        })
        .collect();
    (built, count)
}

/// Export an Omega AIV project to Pixar / ASWF OpenTimelineIO JSON (`.otio`).
pub fn export_otio(p: &Project, out: &Path, opts: &NleOptions) -> Result<NleExportResult> {
    ensure!(!p.movie.scenes.is_empty(), "movie has no scenes");
    let size = opts.size.unwrap_or(p.movie.size);
    let fps = p.movie.fps;
    let rate = f64::from(fps[0]) / f64::from(fps[1].max(1));
    let total_frames = p.movie.frames().max(1) as f64;
    let PreparedMedia {
        media_dir,
        video_src,
        audio_map,
        video_media,
        audio_stems,
    } = prepare_media(p, out, opts)?;

    let mut video_children = Vec::new();
    for (si, scene) in p.movie.scenes.iter().enumerate() {
        let s_f = ticks_to_frames(scene.start, fps) as f64;
        let e_f = ticks_to_frames(scene.end, fps).max(s_f as u64 + 1) as f64;
        let dur_f = e_f - s_f;

        if si > 0
            && let Some(tr) = &scene.transition
        {
            let tr_f = (ticks_to_frames(tr.duration, fps) as f64).clamp(1.0, dur_f);
            let half = (tr_f * 0.5).floor().max(1.0);
            video_children.push(json!({
                "OTIO_SCHEMA": "Transition.1",
                "name": tr.kind,
                "transition_type": if tr.kind == "dissolve" { "SMPTE_Dissolve" } else { "Custom_Transition" },
                "in_offset": otio_time(half, rate),
                "out_offset": otio_time((tr_f - half).max(1.0), rate),
                "metadata": {"omega_aiv": {"kind": tr.kind}},
            }));
        }

        let mut markers = Vec::new();
        for node in &scene.nodes {
            if let aiv_ir::Shape::Text { value, .. } = &node.shape {
                let m_f = ticks_to_frames(
                    scene.start + node.span.as_ref().map_or(0, |sp| sp.start),
                    fps,
                ) as f64;
                markers.push(json!({
                    "OTIO_SCHEMA": "Marker.1",
                    "name": node.id,
                    "color": "GREEN",
                    "marked_range": otio_range(m_f, 1.0, rate),
                    "metadata": {"omega_aiv": {"text": value}},
                }));
            }
        }

        let mut scene_meta = json!({
            "scene_id": scene.id,
            "background": format!("#{:06X}", scene.background),
            "node_count": scene.nodes.len(),
        });
        if let Some(g) = &scene.grade {
            scene_meta["grade"] = serde_json::to_value(g).unwrap_or(Value::Null);
        }

        video_children.push(json!({
            "OTIO_SCHEMA": "Clip.1",
            "name": scene.id,
            "metadata": {"omega_aiv": scene_meta},
            "source_range": otio_range(s_f, dur_f, rate),
            "media_reference": {
                "OTIO_SCHEMA": "ExternalReference.1",
                "name": p.movie.title,
                "target_url": video_src,
                "available_range": otio_range(0.0, total_frames, rate),
            },
            "effects": [],
            "markers": markers,
        }));
    }

    let mut tracks = vec![json!({
        "OTIO_SCHEMA": "Track.1",
        "name": "V1 - Animation",
        "kind": "Video",
        "metadata": {},
        "children": video_children,
        "effects": [],
        "markers": [],
    })];

    let mut audio_clip_count = 0usize;
    let mut next_audio_track = 1usize;

    // Movie-level score & ambience (dynamically split into parallel lanes if clips overlap).
    if !p.movie.audio.is_empty() {
        let movie_clips: Vec<(u64, &aiv_ir::Clip)> =
            p.movie.audio.iter().map(|c| (c.start, c)).collect();
        let (lanes, n) = pack_otio_audio_lanes(
            movie_clips,
            &audio_map,
            "Movie Score & Ambience",
            next_audio_track,
        );
        next_audio_track += lanes.len();
        audio_clip_count += n;
        tracks.extend(lanes);
    }

    // Scene-level dialogue & SFX cues (dynamically split into non-overlapping lanes).
    let scene_audio: Vec<(u64, &aiv_ir::Clip)> = p
        .movie
        .scenes
        .iter()
        .flat_map(|s| s.audio.iter().map(move |c| (s.start + c.start, c)))
        .collect();
    if !scene_audio.is_empty() {
        let (lanes, n) =
            pack_otio_audio_lanes(scene_audio, &audio_map, "Dialogue & SFX", next_audio_track);
        audio_clip_count += n;
        tracks.extend(lanes);
    }

    let doc = json!({
        "OTIO_SCHEMA": "Timeline.1",
        "name": p.movie.title,
        "global_start_time": otio_time(0.0, rate),
        "metadata": {
            "omega_aiv": {
                "format": "Omega AIV",
                "compiler": env!("CARGO_PKG_VERSION"),
                "size": size,
                "fps": fps,
                "duration_ticks": p.movie.duration,
            }
        },
        "tracks": {
            "OTIO_SCHEMA": "Stack.1",
            "name": "tracks",
            "children": tracks,
            "effects": [],
            "markers": [],
            "metadata": {},
        }
    });

    fs::write(out, serde_json::to_vec_pretty(&doc)?).context("write OTIO")?;
    Ok(NleExportResult {
        timeline: out.to_path_buf(),
        media_dir,
        video_media,
        audio_stems,
        scenes: p.movie.scenes.len(),
        audio_clips: audio_clip_count,
    })
}
