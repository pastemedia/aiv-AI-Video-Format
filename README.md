# Omega AIV

**The offline, single-file AI & Cinema 2D/3D Anime Engine.**

Omega AIV compiles human-readable scripts, JSON storyboards, reusable Show Bible characters/sets, 3D cel-shaded meshes, simulated physics/FX, procedural soundtracks, and voiceovers into a single **inert, deterministic, O(1)-seekable `.aiv` file**. No Chromium browser runtime, no cloud lock-in, no frame-by-frame regeneration drift.

[Watch *The Paper Lantern* (720p MP4)](examples/output/cinema_harbor.mp4) ·
[Download `.aiv`](examples/output/cinema_harbor.aiv) ·
[Storyboard JSON](examples/cinema_harbor.json) ·
[AI Authoring Guide](docs/ai-authoring.md) ·
[RFC 0001](spec/rfcs/0001.md)

![The Paper Lantern rendered with Omega AIV — pre-comp rim lighting, rich SVG gradients, cel alpha FX, and cinematic bloom](examples/output/cinema_harbor.png)

---

## Moving together

Give actors the same start time and duration to move them together.
Try [The detour](examples/quick-run.json) with no external assets, or open
**Run demo** in Studio. In [Slipstream](examples/slipstream.json), three
performers run, pause, change places and steer around a gift while speaking.
[Watch the MP4](examples/output/slipstream.mp4) or
[download the editable movie](examples/output/slipstream.aiv).

## Why Omega AIV?

| Advantage | Omega AIV | Browser-based Video Engines (Remotion / HyperFrames) | Frame-by-Frame AI Video Generators |
|---|---|---|---|
| **Runtime & Portability** | Pure Rust CPU renderer · **zero Chromium/Node**, 100% offline | Requires headless Chrome, Node.js, web fonts & bundler | Cloud GPU APIs, credits & opaque MP4s |
| **Character & Set Consistency** | **Generate once** in a reusable Show Bible (`components`, `art`, `cels`, `meshes`) and animate across episodes | Manual React/HTML wiring | Characters & backgrounds drift across shots |
| **Editability & Patching** | Single `.aiv` embeds source + assets; **hash-guarded semantic patches** (`aiv patch`) | Full source repo required | Re-roll entire clip on every tweak |
| **Security & Determinism** | **100% inert** (no JS/scripts/external URLs), bit-exact builds & O(1) frame seeking | Executes arbitrary JS/CSS at render time | Non-deterministic |
| **Built-in Anime & Audio Stack** | Native **3D camera, toon 3D meshes, cloth/fluid sims, SFX, BPM music, TTS & auto lip-sync** | External JS libs / APIs | Separate tools for voice, SFX & score |
| **Human + AI Co-Directing** | Live `--watch` Studio, Point-at-Frame Director Notes, **Human Layer Locks**, split-screen patch diff & **FCPXML/OTIO** export | Code-only or separate NLE | Prompt-only |

---

## Key Features

### Cinema 2D & Native 3D Anime Engine
- **Movie-Grade 2D Compositing**: Isolated `Composite: true` pre-comp groups, real-time alpha-locked directional **rim light & cel shading** (Klaus/Ghibli/Anime looks), silhouette ink outlines, glow, rack-focus `Blur` tracks, scene bloom & color grading, per-character **animation on 2s** (`Step: 2`), squash-and-stretch (`ScaleX`/`ScaleY`/`ShearX`/`ShearY`), cubic Bézier/overshoot/bounce easing, rich local SVG gradients/clipPaths, and lossless RGBA `.aivcel` flipbooks.
- **Native 3D Camera & 2.5D Planes (`camera3d`)**: Animated perspective `Camera3D` (`fov`, `pos`, `rot`, `dofFocus`, `dofStrength`) with per-layer `z3d`, `rotX`, `rotY`, depth sorting, projective homography plane warping, and Depth-of-Field blur.
- **Toon-Shaded 3D Meshes (`mesh3d`, `.aivmesh`)**: Pure-Rust CPU Z-buffered cel/toon rasterizer with 2-band shading, rim highlights, and silhouette/crease ink outlines. Includes **10 anime-ready presets** (`pirate-ship`, `island`, `sword`, `treasure-chest`, `lantern`, `cube`, `sphere`, `cylinder`, `cone`, `torus`) plus Wavefront `.obj` import.

### Built-in Offline Generators (Zero External Models Required)
- **Cloth, Hair & Anime Fluid FX Simulator**: Deterministic Verlet spring-grid cloth (`cloth`) and cel-shaded anime FX (`fluidFx`: `fire`, `smoke`, `water-splash`, `haki-aura`, `speed-lines`, `slash-smear`) baked into lossless `.aivcel`.
- **Procedural Anime SFX & BPM-Locked Music**: 14 anime SFX presets (`sword-slash`, `metal-clash`, `haki-boom`, `explosion`, `taiko-hit`, `ocean-waves`, `whoosh`, `punch-impact`, `energy-charge`, `thunder`, `riser`, etc.) and 5 BPM-locked multi-track score moods (`pirate-adventure`, `anime-battle`, `emotional`, `mystery`, `victory`) rendered to 48 kHz stereo WAV, with cross-scene tracks, auto voice ducking, reverb, EQ, and compression.
- **Offline TTS & Automatic Anime Lip-Sync**: Supports local `piper`/`espeak-ng` with an automatic 100% offline Klatt-style formant fallback (`builtin`), generating 48 kHz WAV + timed mouth visemes (`closed|A|E|I|O|U`) that drive `lipSync` mouth layers directly.

### Works With Any AI + Built-in MCP Server & Agent Skill
- **Any Chat LLM (Gemini, Claude, ChatGPT)**: Export a compact prompt (`aiv story --prompt cinema`) or JSON Schema (`aiv story --schema`) with high-level macros (`cinemaStyle`, `lighting`, `rackFocus`). Paste JSON (even wrapped in prose/Markdown) directly into `aiv story` or Studio.
- **20-Tool MCP Server (`aiv mcp`)**: Closed-loop authoring for Claude Code, Claude Desktop, Cursor, Gemini CLI, and Codex — compile, strictly validate, spatially lint (`aiv_lint`), visually inspect frames & debug contact sheets (`aiv_render_contact_sheet`), read human Director Notes (`aiv_get_director_notes`), apply surgical patches (`aiv_patch`), generate SFX/music/TTS/3D meshes (`aiv_gen_*`), and export.
- **Installable Agent Skill**: Run `aiv skill --install ~/.claude/skills` (or read [`skills/omega-aiv/SKILL.md`](skills/omega-aiv/SKILL.md)).

### Human + AI Co-Directing (`aiv-studio`) & Pro NLE Handoff
- **Live Co-Directing (`aiv-studio --watch film.aiv`)**: Pin **Point-at-Frame Director Notes** on exact objects/coordinates (synced to `<stem>.notes.json`), **lock finalized layers/scenes** so AI agents cannot overwrite human work, preview AI patches with a **Before/After split-screen slider**, swap SVG/PNG/WAV/3D meshes in-place across all shots, record mic audio, and generate SFX/Music/TTS/3D meshes with one click.
- **Show Bible Reuse (`aiv library`)**: Extract reusable characters, rigs, props, art, cels, and looks into a `.json` Show Bible and share across episodes (`--library bible.json`).
- **Pro NLE Export**: Export master H.264/AAC `.mp4`, 48 kHz `.wav`, **Final Cut Pro / DaVinci Resolve / Premiere Pro `.fcpxml`**, and **OpenTimelineIO `.otio`** with separated lossless audio stems.

![Omega AIV Studio live timeline, inspector, and co-directing workspace](examples/output/timeline.png)

---

## Quick Start

### 1. Build from Source

Requires Rust 1.90+, Git, and a C toolchain (`libsdl2-dev` on Linux for the native player; FFmpeg on `PATH` for `.mp4` export).

```sh
# Full workspace (CLI, native player, and Studio):
cargo build --locked --release

# Headless CLI only (no SDL2 required):
cargo build -p aiv-cli --no-default-features --locked --release
```

Binaries are written to `target/release/`: `aiv`, `aiv-studio`, and `aiv-player`. (Prebuilt desktop packages are also published under [GitHub Actions builds](https://github.com/pastemedia/aiv-AI-Video-Format/actions/workflows/ci.yml).)

---

## How to Use

### Option A — Author with Any AI (CLI / Copy-Paste)

```sh
# 1. Get the compact cinema prompt or JSON Schema for Gemini / Claude / ChatGPT:
aiv story --prompt cinema
aiv story --schema

# 2. Compile an AI storyboard JSON into an editable, self-contained .aiv movie:
aiv story examples/cinema_harbor.json --out film.aiv --poster --json

# 3. Validate, spatially lint (rig joints, safe margins, audio clipping) & render a debug contact sheet:
aiv validate film.aiv --strict --json
aiv lint film.aiv --json
aiv sheet film.aiv --out review.png --samples 6 --cols 3 --overlay

# 4. Play natively or export MP4 / WAV / Final Cut / Resolve / Premiere timelines:
aiv play film.aiv
aiv render film.aiv --out film.mp4
aiv render film.aiv --out film.fcpxml
aiv render film.aiv --out film.otio
```

### Option B — Built-in Offline Generators (`aiv gen`) & Show Bibles

```sh
# Generate anime SFX, BPM-locked score, offline TTS (+ visemes), and toon 3D meshes:
aiv gen sfx   --preset sword-slash       --out slash.wav --json
aiv gen music --mood pirate-adventure    --bpm 136 --duration 12 --out bgm.wav --json
aiv gen tts   --text "Set sail now!"     --voice hero --engine auto --out line.wav --json
aiv gen mesh  --preset pirate-ship       --out ship.aivmesh --json
aiv gen mesh  --obj custom_prop.obj      --color "#D8A657" --out prop.aivmesh --json

# Reuse characters, props & sets across episodes with Show Bibles:
aiv library extract film.aiv --out show_bible.json --json
aiv story episode2.json --library show_bible.json --out ep2.aiv --poster --json

# Ingest external AI voiceovers/captions or sprite sheets into inert assets + PROV:
aiv ingest voice narrator.mp3 --alias narrator --captions narrator.srt --out-dir assets --json
aiv ingest sheet flame.png --alias flame --grid 4x2 --auto-key --fps 12 --loop --out-dir assets --json
```

### Option C — Connect AI Agents via MCP (`aiv mcp`)

Add Omega AIV to Claude Code, Claude Desktop, Cursor, or Gemini CLI:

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

Install the bundled Agent Skill so agents automatically follow the compile → lint → contact-sheet → patch loop:

```sh
aiv skill --install ~/.claude/skills
```

### Option D — Human + AI Live Co-Directing in Studio

```sh
# Launch local Studio synced bidirectionally with disk & MCP agents:
aiv-studio --watch film.aiv
```

In Studio:
1. Click **Pin Note** to click/drag anywhere on a frame and leave timestamped direction for an AI agent (or click **Copy for AI** to paste into any chat LLM).
2. Click **🔒 Lock from AI** on any finalized layer or scene to protect human edits from AI patches.
3. Open the **Bible** tab to browse/place reusable rigs, swap art/WAV/meshes across all scenes, drop in mic recordings, or click **+ SFX / + Music / + TTS / + 3D Mesh**.
4. Review incoming AI patches with the **Before / After** split-screen diff slider before applying, then export `.mp4`, `.wav`, `.fcpxml`, `.otio`, or `.aiv`.

---

## Native Player Controls (`aiv play` / `aiv-player`)

| Key / Action | Control |
|---|---|
| `Space` / Click video | Play / Pause |
| Drag timeline / `←` `→` | Scrub / Step single frame |
| `Home` / `End` | Jump to start / end |
| `L` / `M` / `F` | Loop / Mute / Fullscreen |
| `O` / `Esc` / `Q` | Open file / Quit |

---

## Documentation & Specifications

- **AI Authoring & Closed-Loop Agents**: [docs/ai-authoring.md](docs/ai-authoring.md) · [skills/omega-aiv/SKILL.md](skills/omega-aiv/SKILL.md) · [MCP & NLE Reference](skills/omega-aiv/references/mcp-and-nle.md)
- **Storyboard, Directions & Cast Guide**: [docs/ai.md](docs/ai.md)
- **Studio Editor Guide**: [docs/studio.md](docs/studio.md)
- **Wire Format & Feature Reference**: [docs/alpha.md](docs/alpha.md) · [RFC 0001](spec/rfcs/0001.md) · [Grammar](spec/grammar/core.ebnf) · [Schemas](spec/schemas)
- **Verification, Recovery & Contributing**: [docs/verification.md](docs/verification.md) · [docs/recovery.md](docs/recovery.md) · [CONTRIBUTING.md](CONTRIBUTING.md)

## Compatibility & Testing

Desktop `1.0.0-rc.56` preserves byte-exact compatibility for pure 2D RC1–RC55 documents and gates new optional wire capabilities (`motion2d`, `precomp2d`, `svg-rich`, `cel_alpha`, `movie_audio`, `camera3d`, `mesh3d`) only when used. Run the full verification suite:

```sh
cargo fmt --all --check
cargo clippy --workspace --locked --all-targets -- -D warnings
cargo test --workspace --locked --release
```
