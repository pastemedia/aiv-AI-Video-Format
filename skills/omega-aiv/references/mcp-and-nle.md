# Omega AIV MCP Server, Pro NLE Export & Generative Media Ingest

## 1. MCP Server Setup (`aiv mcp`)

Add Omega AIV to Claude Desktop, Claude Code, Cursor, Gemini CLI, or Codex:

```json
{
  "mcpServers": {
    "omega-aiv": {
      "command": "aiv",
      "args": ["mcp", "--root", "/path/to/workspace"]
    }
  }
}
```

### MCP Tools (20 total)
- `aiv_get_guide` — fetch `cinema`/`directions`/`full` prompts, JSON Schema, and `cinema_harbor` reference
- `aiv_compile_story` — compile storyboard JSON or Cast script -> `.aiv` with optional Show Bible `libraries`, `POST` + `PROV` + auto-lint
- `aiv_extract_library` — extract reusable Show Bible JSON (`art`, `cels`, `components`, `looks`, etc.) from any `.aiv` or storyboard `.json`
- `aiv_inspect_library` — inspect a Show Bible JSON to list every reusable asset ID and component overridable part ID
- `aiv_get_director_notes` — read human Point-at-Frame Director Notes and `locks` pinned in `aiv-studio --watch` (`<stem>.notes.json`) with exact scene, time, world coords, hit object, and current `source_sha256`
- `aiv_resolve_note` — mark a human Director Note resolved (or reopen it) after applying fixes so Studio updates live
- `aiv_validate` — strict container hash, recompilation, and media verification
- `aiv_lint` — deterministic spatial, rig-joint, safe-margin, and audio checks
- `aiv_inspect_frame` — exact computed world bounding boxes, pivots, and audio loudness at `at` seconds
- `aiv_render_frame` — render PNG at `at` seconds (returns MCP `image` block)
- `aiv_render_contact_sheet` — render N-panel timestamped PNG grid with optional `--overlay` (returns MCP `image` block)
- `aiv_patch` — SHA-256-guarded semantic patch (`.aiv`, enforces human `locks` from `<stem>.notes.json`) or RFC 6902 JSON Patch (`.json`)
- `aiv_pack_cel` — pack PNG/SVG frames or sprite sheet into lossless RGBA `.aivcel`
- `aiv_ingest_voice` — normalize TTS audio to 48kHz PCM16 WAV + parse `.srt`/`.vtt`/Whisper JSON captions + `PROV`
- `aiv_ingest_sheet` — convert & auto-key AI sprite sheet PNG/JPG/WebP into lossless RGBA `.aivcel` + `PROV`
- `aiv_gen_sfx` — synthesize offline 48kHz stereo anime SFX WAV (14 presets)
- `aiv_gen_music` — synthesize BPM-locked multi-track anime background score WAV (5 moods)
- `aiv_gen_tts` — synthesize offline voice dialogue WAV + automatic anime lip-sync visemes (`closed|A|E|I|O|U`)
- `aiv_gen_mesh` — generate inert toon-shaded 3D `.aivmesh` from 10 anime presets or Wavefront `.obj`
- `aiv_export` — export `.mp4`, `.wav`, `.fcpxml` (Final Cut/Resolve/Premiere), or `.otio` (OpenTimelineIO)

## 2. Pro NLE Timeline Handoff

Export edit-ready timelines with rendered master video and separated lossless 48 kHz audio stems:

```sh
# Apple Final Cut Pro / DaVinci Resolve / Adobe Premiere Pro (FCPXML 1.10):
aiv render film.aiv --out film.fcpxml

# Pixar / ASWF OpenTimelineIO (.otio):
aiv render film.aiv --out film.otio

# Fast timeline-only export without invoking FFmpeg (for CI or custom relinking):
aiv render film.aiv --out film.otio --timeline-only
```

Outputs `<stem>_media/<stem>.mp4`, per-asset lossless `<stem>_media/<alias>.wav`, mixed `<stem>_media/<stem>_mix.wav`, scene cuts, transitions, and title/dialogue markers.

## 3. Generative Media Ingestion (`aiv ingest`)

```sh
# 1. Ingest TTS audio + word/subtitle timestamps (.srt, .vtt, or Whisper/ElevenLabs JSON):
aiv ingest voice narrator.mp3 --alias narrator --speaker Aya --captions narrator.json \
  --generator elevenlabs --model eleven_multilingual_v2 --out-dir assets --json

# 2. Ingest AI-generated sprite sheet (auto-detects corner chroma background):
aiv ingest sheet run_sheet.png --alias ayaRun --grid 4x2 --auto-key --fps 12 --loop \
  --generator imagen --model imagen-4 --out-dir assets --json

# 3. Build a consolidated PROV provenance manifest for embedding into .aiv:
aiv ingest provenance assets/narrator.wav assets/ayaRun.aivcel \
  --generator "gemini+imagen" --out prov.json
```
