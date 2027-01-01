# AI-Native Authoring Guide (Gemini, Claude, ChatGPT & MCP)

Omega AIV is designed so **any general-purpose AI**—whether a web chat model (**Gemini, Claude, ChatGPT, local LLMs**) or a tool-capable coding/multimodal agent (**Claude Desktop/Code, Gemini CLI, Cursor, MCP clients**)—can direct, inspect, critique, and refine movie-grade 2D animation while keeping every `.aiv` file 100% inert, editable, and offline at playback.

---

## 1. Zero-Tool Chat Workflow (Gemini, Claude, ChatGPT)

Any chat model can author a movie-grade 2D short in one turn using the compact **Cinema 2D prompt** (~900 tokens, instead of the full 36 KB reference prompt):

```sh
# Copy the focused cinema 2D prompt into Gemini, Claude, or ChatGPT:
aiv story --prompt cinema

# Or print the full JSON Schema (Draft 2020-12) for Structured Outputs:
aiv story --schema

# Or inspect the reference cinema showcase:
aiv story --example cinema
```

Paste the prompt + your brief (e.g. *"A 6-second Ghibli-inspired sunset scene of a cat watching a train cross a misty bridge with warm rim lighting, drifting sparks, and a rack focus"*) into Gemini, Claude, or ChatGPT.

Then pipe or save the model's reply directly into `aiv story`—even if the model wrapped the JSON in markdown fences or conversational text, `aiv story` extracts the JSON cleanly:

```sh
# Compile straight from an AI reply, embed poster + provenance, and print SHA-256:
aiv story reply.txt --out film.aiv --poster --json

# Run deterministic spatial, rig-joint, safe-margin, and audio checks:
aiv lint film.aiv --json

# Render a 6-panel timestamped contact sheet (with bounding-box/pivot overlay):
aiv sheet film.aiv --out review.png --samples 6 --cols 3 --overlay

# Export final 1280x720 H.264 + AAC MP4:
aiv render film.aiv --out film.mp4
```

To refine the video in Gemini, Claude, or ChatGPT, attach `review.png` + the JSON output of `aiv lint film.aiv --json` and ask for adjustments!

### High-Level Cinema Macros (Built for LLMs)
General-purpose models don't have to hand-tune low-level shader/keyframe JSON:
- **Scene `"cinemaStyle"`**: `"ghibli"`, `"klaus"`, `"cinema"`, `"moonlight"`, `"golden"`, `"anime"`, `"noir"` — configures balanced color grading, bloom, film grain, vignette, and temperature in one keyword.
- **Layer `"lighting"`**: `"klaus-warm"`, `"klaus-cool"`, `"golden-rim"`, `"moonlight"`, `"cel-ink"`, `"glow-warm"`, `"glow-cool"` — configures alpha-locked rim lights, cel shading, ink outlines, or glow halation and automatically enables `"composite": true` on groups.
- **Scene `"rackFocus"`**: `{"from": "fgGroup", "to": "bgLantern", "at": 1.2, "duration": 1.0, "blur": 8.0}` — synchronizes opposing depth-of-field blur curves automatically.

---

## 2. Closed-Loop Agent Authoring via Built-In MCP Server (`aiv mcp`)

`aiv mcp` runs a zero-dependency Model Context Protocol (JSON-RPC 2.0 over stdio) server scoped to a workspace directory (`--root`, defaulting to CWD):

```json
{
  "mcpServers": {
    "omega-aiv": {
      "command": "/path/to/aiv",
      "args": ["mcp", "--root", "/path/to/your/project"]
    }
  }
}
```

### Exposed MCP Tools
| Tool | Purpose |
|---|---|
| `aiv_get_guide` | Fetch `cinema` / `directions` / `full` prompt, JSON Schema, and `cinema_harbor` example |
| `aiv_compile_story` | Compile storyboard JSON or Cast script → `.aiv` (with `POST` poster + `PROV` provenance) + automatic lint |
| `aiv_validate` | Strict container hash, recompilation, and embedded media verification |
| `aiv_lint` | Deterministic spatial, rig-connectivity, text safe-margin, and audio clipping checks |
| `aiv_inspect_frame` | Exact world-space bounding boxes, pivots, depths, opacities, and audio loudness at `at` seconds |
| `aiv_render_frame` | Render a single PNG frame and return it directly as an MCP `image` content block |
| `aiv_render_contact_sheet` | Render an N-panel timestamped contact sheet PNG (with optional debug overlays) as an MCP `image` |
| `aiv_patch` | Hash-guarded semantic patch on `.aiv` (`set_object`, `set_scene`, `add_track`, `clear_tracks`, `set_movie`) or RFC 6902 JSON Patch on storyboard `.json` |
| `aiv_pack_cel` | Pack PNG/SVG frames or slice a grid sprite sheet PNG (with optional chroma-key matting) into lossless RGBA `.aivcel` |
| `aiv_ingest_voice` | Normalize external TTS audio (MP3/M4A/WAV) into 48 kHz PCM16 WAV + parse `.srt`/`.vtt`/Whisper JSON captions + `PROV` |
| `aiv_ingest_sheet` | Convert, slice, and auto-key an AI sprite sheet (PNG/JPG/WebP) into lossless RGBA `.aivcel` + `PROV` |
| `aiv_export` | Export `.aiv` to `.mp4`, `.wav`, Final Cut/Resolve/Premiere `.fcpxml`, or OpenTimelineIO `.otio` |

### Exposed MCP Prompts & Resources
- **Prompts**: `author_cinema_2d`, `author_directions`
- **Resources**: `aiv://prompts/cinema`, `aiv://prompts/directions`, `aiv://prompts/full`, `aiv://schema/story`, `aiv://examples/cinema_harbor`, `aiv://skill/omega-aiv`

### Installable Agent Skill (`skills/omega-aiv/`)
Install the bundled skill into Claude Code, Codex, Cursor, Gemini CLI, or any Agent Skills-compatible directory in one offline command:

```sh
aiv skill --install ~/.claude/skills
# or inspect SKILL.md directly:
aiv skill --print
```

---

## 3. Incremental Semantic Patching (`aiv patch`)

Instead of regenerating a full storyboard when directing small adjustments, apply SHA-256-guarded semantic patches directly to `.aiv` files or storyboards:

```json
{
  "version": 1,
  "base_source_sha256": "<sha256 from aiv story --json or aiv validate>",
  "ops": [
    {"op": "set_object", "scene": "harbor_release", "object": "titleCard", "property": "Color", "value": "#FFE08A"},
    {"op": "set_scene", "scene": "harbor_release", "property": "Grade", "value": {"filter": "golden", "bloom": 0.4}},
    {"op": "add_track", "scene": "harbor_release", "object": "ayaGroup", "property": "Blur", "from": 0, "to": 6, "start": "3s", "end": "4.5s", "ease": "ease-in-out"}
  ]
}
```

```sh
aiv patch film.aiv --patch tweaks.json --out film_v2.aiv --json
# Preview without writing:
aiv patch film.aiv --patch tweaks.json --dry-run --json
```

---

## 4. Pro NLE Timeline Handoff (Final Cut Pro, DaVinci Resolve, Premiere Pro)

Export scene cuts, transitions, title/dialogue markers, rendered master MP4, and separated lossless 48 kHz WAV stems directly to industry NLE formats:

```sh
# Apple Final Cut Pro / DaVinci Resolve / Adobe Premiere Pro (FCPXML 1.10):
aiv render film.aiv --out film.fcpxml

# Pixar / ASWF OpenTimelineIO (.otio):
aiv render film.aiv --out film.otio

# Fast timeline-only export without rendering media stems:
aiv render film.aiv --out film.otio --timeline-only
```

---

## 5. Generative Asset Ingestion (`aiv ingest`, Baked Inert into `.aiv`)

Normalize external AI-generated voiceovers, subtitle/word timestamps, and sprite sheets into inert local Omega AIV assets with cryptographic `PROV` provenance:

```sh
# 1. Normalize TTS audio (MP3/M4A/WAV) -> 48kHz PCM16 WAV + timed captions (.srt/.vtt/Whisper JSON):
aiv ingest voice narration.mp3 --alias narrator --speaker Aya --captions narration.srt \
  --generator elevenlabs --model eleven_multilingual_v2 --out-dir assets --provenance-out prov.json --json

# 2. Slice & auto-key an AI sprite sheet (PNG/JPG/WebP) -> lossless RGBA .aivcel:
aiv ingest sheet walk_sheet.png --alias walk --grid 4x2 --auto-key --fps 12 --loop \
  --generator imagen --model imagen-4 --out-dir assets --json

# 3. Consolidate PROV provenance across multiple generated assets:
aiv ingest provenance assets/narrator.wav assets/walk.aivcel --generator "gemini+imagen" --out prov.json
```

Reference ingested aliases via `--assets assets` in `aiv story` and embed `prov.json` with `--provenance prov.json`.
