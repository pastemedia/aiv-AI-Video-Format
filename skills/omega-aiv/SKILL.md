---
name: omega-aiv
description: Direct, lint, visually inspect, semantically patch, and export movie-grade 2D animated videos as single-file inert Omega AIV (.aiv) containers, MP4/WAV deliverables, and FCPXML/OTIO NLE timelines. Use when creating 2D animated shorts, motion graphics, character dialogues, storyboard-to-video pipelines, or converting AI-generated voiceovers and sprite sheets into offline editable animation.
---

# Omega AIV — Movie-Grade 2D Animation Skill

Author deterministic, inert, single-file 2D animated movies (`.aiv`) with zero browser/Chromium runtime. Every output embeds human-editable source, deterministic IR, lossless SVG/PNG/RGBA `.aivcel` flipbooks, 48 kHz audio, and optional `POST` poster + `PROV` provenance chunks.

## Closed-Loop Agent Workflow

Follow this exact 6-step loop when authoring any video (via CLI or the built-in `aiv mcp` server):

### 1. Choose the Right Authoring Mode
- **Movie-grade 2D cinema** (custom characters, atmospheric landscapes, Klaus-style rim lighting, cel shading, rack focus, bloom, cel FX): start from `aiv story --prompt cinema` (or `aiv_get_guide` with `mode: "cinema"`).
- **Dialogue / character staging** (fast multi-actor scenes, walks, handoffs, camera coverage): start from `aiv story --prompt directions`.
- **Full JSON Schema** (for Structured Outputs): `aiv story --schema`.

### 2. Reuse Characters, Props & Sets via Show Bibles (Generate Once)
Instead of regenerating character/prop/set art for every shot or episode:
- Define each character, prop, or parallax set **once** in `components` and direct shot-specific acting via per-instance `"overrides": {"head": {"rotation": -18, "keys": [...]}, "arm": {...}}` (with `"lighting"`, `"stepFrames"`, and `"rackFocus"` auto-enabling unified compositing).
- Extract & share a **Show Bible** across episodes:
```sh
# Extract reusable art, cels, components, and looks from any .aiv or storyboard .json:
aiv library extract film.aiv --out show_bible.json --json
aiv library inspect show_bible.json --json

# Direct Episode 2 against the same cast & sets (via --library or "libraries": ["show_bible.json"]):
aiv story ep2.json --library show_bible.json --out ep2.aiv --poster --json
```
- **Built-in Offline Anime Engine (Zero External Dependencies)**:
  - **Native 3D Camera & 2.5D Planes**: add `camera3d` (`fov`, `pos`, `rot`, `dofFocus`, `dofStrength`, `keys`) on scenes and `z3d`, `rotX`, `rotY` on layers.
  - **Toon 3D Meshes (`.aivmesh`)**: declare `meshes` (`pirate-ship`, `island`, `sword`, `treasure-chest`, `lantern`, `cube`, `sphere`, `cylinder`, `cone`, `torus`, or inline Wavefront `obj`) and render with `kind: "mesh"`.
  - **Cloth / Hair & Anime Fluid FX Sims**: declare deterministic Verlet `cloth` or `fluidFx` (`fire`, `smoke`, `water-splash`, `haki-aura`, `speed-lines`, `slash-smear`) — baked into lossless `.aivcel`.
  - **Procedural Anime SFX, BPM Music & Offline TTS + Lip-Sync**: declare `sfx` (14 presets), `music` (`pirate-adventure`, `anime-battle`, `emotional`, `mystery`, `victory`), and `tts` (`builtin` or `auto` with `piper`/`espeak-ng`) + `"lipSync": {"tts": "<id>", "at": 0.2}` on mouth layers, or generate standalone files via `aiv gen sfx|music|tts|mesh`.
- If the user supplies external AI voiceovers, subtitles, or sprite sheets, bake them inert first:
```sh
aiv ingest voice narration.mp3 --alias narrator --captions narration.srt --out-dir assets --json
aiv ingest sheet flame_sheet.png --alias flame --grid 4x2 --auto-key --fps 12 --loop --out-dir assets --json
```
Always pass `--assets assets` to `aiv story` (or `assets_dir` in MCP `aiv_compile_story`) so only explicit aliases are embedded.

### 3. Compile & Stamp Poster + Provenance
```sh
aiv story storyboard.json --library show_bible.json --assets assets --out film.aiv --poster --provenance prov.json --json
aiv validate film.aiv --strict --json
```
Keep the returned `source_sha256` for incremental patching.

### 4. Lint Spatially & Visually Review via Contact Sheet (REQUIRED)
Never deliver a video blind—always inspect both geometry and pixels:
```sh
# Catch floating rig joints, edge-clipped text, offscreen layers, or clipping audio:
aiv lint film.aiv --json

# Render a 6-panel timestamped contact sheet with bounding-box, pivot, and safe-margin overlays:
aiv sheet film.aiv --out review.png --samples 6 --cols 3 --overlay --json
```
Inspect `review.png` (or the base64 `image` returned directly by MCP `aiv_render_contact_sheet`). Check character joint alignment (magenta `+` pivots), title safe margins (green text boxes inside amber 5% frame), and lighting/focus transitions.

### 5. Direct Iteratively with Hash-Guarded Semantic Patches & Human Director Notes
When collaborating live with a human running `aiv-studio --watch film.aiv`:
- Read pinned Point-at-Frame Director Notes via MCP `aiv_get_director_notes` (gives exact `scene_id`, `time_sec`, clicked world `[x, y]`, hit `object_id`, and `current_source_sha256`).
- Apply surgical fixes with `aiv_patch` (Studio live-reloads automatically) and mark the note done with `aiv_resolve_note`.
For CLI adjustments (colors, lighting `Fx`, `Grade`, positions, text, or blur/motion tracks), patch directly instead of regenerating the entire storyboard:
```sh
aiv patch film.aiv --patch tweaks.json --dry-run --json
aiv patch film.aiv --patch tweaks.json --out film.aiv --force --json
```
For storyboard JSON edits, `aiv patch storyboard.json --patch ops.json` applies SHA-256-guarded RFC 6902 JSON Patch (`add` / `replace` / `remove`).

### 6. Export Final Deliverables & Pro NLE Timelines
```sh
# Master 1280x720 H.264 + AAC MP4:
aiv render film.aiv --out film.mp4

# Pro NLE handoff (Final Cut Pro / DaVinci Resolve / Premiere Pro):
aiv render film.aiv --out film.fcpxml
aiv render film.aiv --out film.otio
```
Humans can also open `aiv-studio --watch film.aiv` for live co-directing: pin Point-at-Frame Director Notes, lock finalized layers/scenes from AI overwrites, browse/place/swap Show Bible characters & voice recordings, review AI semantic patches with a Before/After split-screen diff slider + per-op cherry-picking, and export `.mp4`, `.wav`, `.fcpxml`, `.otio`, Show Bible `.json`, or debug contact sheets directly from Studio.

## Critical Guardrails
- **Human Layer Locks**: Always call `aiv_get_director_notes` before patching; `locks` lists layers/scenes locked by the human director. `aiv_patch` refuses edits targeting locked objects (or children of locked groups/scenes) until the human unlocks them in Studio.
- **Rig Pivot Rule**: On any child layer with `pivot: [px, py]`, `center` positions the **pivot joint** in parent space (not the geometric box center). Always verify with `aiv lint` and `aiv sheet --overlay`.
- **Inert SVG Only**: Use `<defs>`, `<linearGradient>`, `<radialGradient>`, `<stop>`, and `<clipPath>` with strictly local `url(#id)`. Never emit `<script>`, `<style>`, `<text>`, `<image>`, `<use>`, `<foreignObject>`, or external URLs inside SVG.
- **No Unused Art**: Every declared `art` ID must be referenced by at least one layer or `cels` frame.

## Bundled References
- Read [references/cinema-recipes.md](references/cinema-recipes.md) for high-level cinema macros (`cinemaStyle`, `lighting`, `rackFocus`), easing curves, audio DSP, and semantic patch op formats.
- Read [references/mcp-and-nle.md](references/mcp-and-nle.md) for MCP server configuration (`aiv mcp`), NLE timeline export details, and generative media ingestion recipes.
