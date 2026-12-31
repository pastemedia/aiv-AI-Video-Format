# Omega AIV — Blood AI Reels Drama & 3D Cinema Studio (`blood_aiv`)

A standalone, clean-room **Blood (`v0.0.28`)** prototype exploring **2D, 2.5D, 3D, photorealistic path tracing, and multi-shot 9:16 vertical AI Reels Drama video making** on branch `feat/3d-video`.

The production Rust workspace (`Cargo.toml`, `crates/*`, `spec/*`, `examples/*`, `tests/*`) remains completely untouched. Everything here lives inside `experimental/blood-aiv/` and implements the native **AIV 1.0** binary container layout from [`spec/rfcs/0001.md`](../../spec/rfcs/0001.md) §3.1–3.4: it verifies and inspects Rust-generated `.aiv` containers, authors and self-corrects inert `DramaReelDoc` IR, and delegates rendering across three pluggable backends — preserving Omega AIV's core invariant that **`.aiv` files are strictly inert, deterministic, offline data**.

---

## AI-Native Authoring Loop

Instead of asking an LLM to write and debug brittle imperative 3D code per video, `blood_aiv` keeps AI authoring grounded in declarative, schema-validated JSON IR with fast CPU feedback:

```text
  LLM / Author
       │
       ▼
  Inert DramaReelDoc JSON  (or packed .aiv container)
       │
       ▼
  drama-qa --audio --json  (millisecond CPU checks: framing, focus, fog,
       │                    exposure, overlaps, titles/captions, W3C flash
       │                    safety, 16-bit PCM peak / RMS / clipping)
       ▼
  drama-patch / --auto-fix (fail-closed semantic JSON patches)
       │
       ├──► drama-render       Pure-Blood 4-core CPU PBR (zero render deps)
       ├──► pixar-render       Local Blender 4.0+ Cycles + AgX stylized 3D
       └──► bloodshot-export   Bloodshot v0.1.x OpenPBR / glTF / AgX bridge
       │
       ▼
  Verified AIV 1.0 (.aiv) + H.264 / AAC 48 kHz Stereo MP4 + Contact Sheet
```

---

## Render Backends

| Backend | Command | Strengths | Dependencies |
| :--- | :--- | :--- | :--- |
| **Pure-Blood CPU PBR** | `drama-render` / `drama-demo` / `render` | Deterministic, zero external render deps, 4-core parallel (`std.tasks`), fast contact sheets, full post-FX & bitmap Reels captions | Blood `0.0.28` (+ `ffmpeg` for MP4) |
| **Local Pixar-Style 3D Cinema** | `pixar-render` | Blender Cycles + **AgX** + `FOG_GLOW` bloom, sculpted subsurf characters (SSS skin, corneal eyes/iris/lashes, arched brows, curved smiling/speaking lips, layered swept hair, tailored trenchcoats & closed knit scarves), wet wooden pier/harbor/rooftop 3D sets, physical DoF bokeh, Pillow TrueType viral Reels captions, `PIXAR_RESUME=1`, FFmpeg `hqdn3d` + H.264/AAC | Blood `0.0.28`, Blender `4.0+`, Python Pillow, `ffmpeg` |
| **Bloodshot Cinema Bridge** | `bloodshot-export` | Emits idiomatic [Bloodshot](https://github.com/anomalyco/bloodshot) `v0.1.x` film code (`<slug>.blood` with `Scene3D`, `Camera3D.photograph`, `begin_shutter`, OpenPBR `Material3D`, `CinemaGrade`, live `--set` params, `stage.scouting`), `bloodshot_project.json` (v1 schema), `aiv_bloodshot_manifest.json`, and `run_bloodshot.sh` | Blood `0.0.28` (optional Bloodshot checkout for final path trace) |

---

## Requirements

- **Blood `0.0.28`** (`x86-64-v3` or `arm64` Linux / macOS; Windows toolchain is experimental in `0.x`):
  ```sh
  export PATH="$HOME/.blood/bin:$PATH"
  blood --version
  ```
  Zero external Blood packages are required — the Blood engine uses only `std`.
- **FFmpeg** on `PATH` for H.264 + AAC MP4 encoding and `hqdn3d` denoising (optional if outputting PNG sequences + WAV only).
- **Blender `4.0+`** and Python **Pillow** (optional, required only for `pixar-render`).

---

## Build & Test

```sh
cd experimental/blood-aiv
blood check
blood lint
blood test --all-reaching
blood build -o blood_aiv
```

Current verified baseline: **`ok: check`**, **`ok: 0 lint findings`**, **`42 / 42` tests passing**.

---

## Quickstart & CLI Reference

### 1. AI-Native Authoring Loop (QA & Semantic Patching)

```sh
# Print the compact AI Director prompt for generating new 9:16 drama reels
./blood_aiv drama-prompt

# Millisecond CPU pre-render QA (framing, focus, fog, exposure, flash-safety, PCM audio)
./blood_aiv drama-qa examples/drama_rain_betrayal.json --audio --json

# Auto-heal fixable QA findings and pack a verified inert .aiv bundle
./blood_aiv drama-qa examples/drama_rain_betrayal.json \
  --audio \
  --auto-fix out/healed.json \
  --out-aiv out/healed.aiv

# Apply targeted semantic JSON patches (fail-closed validation)
./blood_aiv drama-patch examples/drama_rain_betrayal.json \
  --patch examples/patch_noir_to_golden.json \
  --out out/patched_reel.json \
  --out-aiv out/patched_reel.aiv \
  --force
```

### 2. Pixar-Style 3D Drama Rendering (Blender Cycles + AgX)

```sh
# Fast contact-sheet audit before full animation render
./blood_aiv pixar-render examples/drama_last_train_home.json \
  --out-dir out/last_train_home_pixar \
  --width 432 --height 768 --samples 24 \
  --contact-sheet out/last_train_home_pixar/contact_sheet.png \
  --aiv out/last_train_home_pixar/last_train_home_pixar.aiv \
  --sheet-only

# Full 10s vertical MP4 render (12 fps Cycles -> FFmpeg hqdn3d denoised 24 fps H.264+AAC)
./blood_aiv pixar-render examples/drama_last_train_home.json \
  --out-dir out/last_train_home_pixar \
  --width 360 --height 640 --fps 12 --samples 8 \
  --contact-sheet out/last_train_home_pixar/contact_sheet.png \
  --aiv out/last_train_home_pixar/last_train_home_pixar.aiv \
  --mp4 out/last_train_home_pixar/last_train_home_pixar.mp4

# Resume an interrupted Blender Cycles sequence from existing frame_*.png files
PIXAR_RESUME=1 blender --background --python scripts/pixar_cinema_render.py -- \
  out/last_train_home_pixar/source_reel.json \
  --out-dir out/last_train_home_pixar \
  --width 360 --height 640 --fps 12 --samples 8 \
  --audio out/last_train_home_pixar/audio.wav \
  --contact-sheet out/last_train_home_pixar/contact_sheet.png \
  --mp4 out/last_train_home_pixar/last_train_home_pixar.mp4
```

### 3. Pure-Blood AI Reels Drama Studio

```sh
# Export built-in drama reel JSON scripts
./blood_aiv drama-export-demos examples

# Render the flagship 12s 9:16 noir thriller ("THE LAST SIGNAL")
./blood_aiv drama-demo rain_betrayal \
  --out-dir out/drama_reel \
  --width 360 --height 640 --fps 24 --samples 4 \
  --contact-sheet out/drama_reel/contact_sheet.png \
  --aiv out/drama_reel/the_last_signal.aiv \
  --mp4 out/drama_reel/the_last_signal.mp4

# Fast contact-sheet preview of a custom reel JSON or packed .aiv
./blood_aiv drama-render examples/drama_golden_reunion.json \
  --out-dir out/drama_golden \
  --width 360 --height 640 --samples 6 \
  --contact-sheet out/drama_golden/contact_sheet.png \
  --sheet-only

# Pack, validate, and inspect a drama reel .aiv container directly
./blood_aiv drama-pack examples/drama_rain_betrayal.json --out out/reel.aiv --force
./blood_aiv validate out/reel.aiv
./blood_aiv inspect out/reel.aiv
```

### 4. Bloodshot Cinema Bridge

```sh
# Export inert AIV IR to a Bloodshot v0.1.x bridge bundle
# (writes <slug>.blood, bloodshot_project.json, aiv_bloodshot_manifest.json,
#  run_bloodshot.sh, source_reel.json, and optional audio.wav)
./blood_aiv bloodshot-export examples/drama_rain_betrayal.json \
  --out-dir out/bloodshot_export \
  --with-audio
```

> **Note:** `blood check` automatically scans all `*.blood` files recursively inside `experimental/blood-aiv/`. Export Bloodshot bundles outside this directory (or remove/rename generated `out/*/*.blood` files) before running `blood check`.

### 5. Single-Scene 2D / 2.5D / 3D / Photoreal & Container Interop

```sh
./blood_aiv inspect ../../examples/output/sunrise.aiv
./blood_aiv validate ../../examples/output/sunrise.aiv
./blood_aiv export-demos examples
./blood_aiv pack examples/demo_photoreal.json --out out/photoreal.aiv --force
./blood_aiv render out/photoreal.aiv --at 0.5 --width 640 --height 360 --samples 32 --out out/photoreal.png --force
./blood_aiv render-seq out/photoreal.aiv --out-dir out/seq --frames 24 --fps 24 --width 360 --height 640 --samples 8
./blood_aiv demo 2d --at 1.0 --out out/demo_2d.png --force
./blood_aiv demo 25d --at 1.0 --out out/demo_25d.png --force
./blood_aiv demo 3d --at 1.0 --samples 4 --out out/demo_3d.png --force
./blood_aiv demo photoreal --at 0.5 --samples 24 --out out/photoreal.png --force
```

---

## Included Drama Reels & Fixtures

| Fixture | Title / Purpose | Format |
| :--- | :--- | :--- |
| `examples/drama_last_train_home.json` | **LAST TRAIN HOME** — monsoon pier romance (Meera & Aarav, lantern, rain -> golden reunion) | 9:16, 4 shots, 10.0s, `golden_drama`, `emotional_piano` |
| `examples/drama_rain_betrayal.json` | **THE LAST SIGNAL** — rain-soaked neon rooftop thriller (Mira & Kai, lightning, twist close-up) | 9:16, 5 shots, 12.0s, `noir_neon`, `dark_thriller` |
| `examples/drama_golden_reunion.json` | **BEFORE SUNSET** — golden-hour balcony/pier reunion (Aria & Dev) | 9:16, 3 shots, 7.5s, `golden_drama`, `emotional_piano` |
| `examples/patch_noir_to_golden.json` | Semantic patch transforming `rain_betrayal` into a golden-hour piano cut (7 ops) | `DramaPatchDoc` JSON |
| `examples/demo_{2d,25d,3d,photoreal}.json` | Single-scene fixtures spanning 2D AA, 2.5D parallax/DoF, 3D ray-cast, and path tracing | `SceneDoc` JSON |

---

## Architecture

| File | Responsibility |
| :--- | :--- |
| `src/container.blood` | AIV 1.0 binary container reader, strict verifier (magic, version, alignment padding, single-frame Zstd, SHA-256, JSON `INDX`, budgets), and self-verifying packer |
| `src/math3d.blood` | `Vec3`, `Ray`, deterministic SplitMix64 `Rng`, easing curves, linear/sRGB conversions, ACES filmic tone mapping |
| `src/png.blood` | Pure-Blood RGBA8 PNG encoder (`std.compress.deflate.deflate_zlib` + IEEE `crc32`) |
| `src/scene.blood` | Inert `@derive(std.Json)` single-scene IR (`2d`, `2.5d`, `3d`, `photoreal`), validator, keyframe evaluators, and demos |
| `src/renderer.blood` | Deterministic single-scene renderer (2D AA, 2.5D parallax/DoF, 3D ray-caster, Monte Carlo path tracer) |
| `src/drama.blood` | Multi-shot **AI Reels Drama IR (`DramaReelDoc`)**, validator, `ShotCursor` resolver, AI Director prompt, and built-in drama demos |
| `src/rig3d.blood` | Procedural 3D articulated characters (capsules, trenchcoats, scarves, hair/hoods, expressive brows/eyes/catchlights, walk cycles & lip-sync), 5 environments, bounding-sphere culling |
| `src/cinema_render.blood` | 4-core parallel deterministic Cinema PBR/NEE renderer (`std.tasks.for_n_bounded`) with Dutch roll, handheld shake, thin-lens rack focus, wet puddle reflections, lit skylines, fog halos, and 3D rain |
| `src/postfx.blood` | Bilateral HDR denoiser, separable anamorphic bloom, transitions (`cut`, `dissolve`, `dip_black`, `flash_cut`, `whip_pan`), 5 color grade LUTs, chromatic aberration, vignette, film grain, letterbox |
| `src/textfx.blood` | Scalable bitmap font, viral Reels kinetic karaoke captions (speaker badge, rounded pill, gold active word), title cards, and contact sheet compositor |
| `src/audio.blood` | Deterministic 48 kHz 16-bit PCM stereo WAV soundtrack & foley synthesizer (rain bed, mood scores, thunder/boom/heartbeat/riser/chime SFX, dialogue ducking, reverb, `tanh` limiter) |
| `src/drama_pipeline.blood` | Drama frame compositor & AIV 1.0 packer embedding `POST` poster PNG and `ASST` 48 kHz WAV |
| `src/ai_author.blood` | Fail-closed semantic JSON patching engine (`DramaPatchDoc` / `DramaPatchOp`) for targeted AI edits |
| `src/drama_qa.blood` | Millisecond CPU pre-render QA & auto-fix engine (framing, clipping, overlaps, rack focus, fog, exposure, bloom, dialogue CPS, W3C flash-safety, PCM audio peak/RMS/clipping) |
| `src/bloodshot_bridge.blood` | Inert AIV -> Bloodshot `v0.1.x` bridge generating `<slug>.blood`, `bloodshot_project.json`, `aiv_bloodshot_manifest.json`, and `run_bloodshot.sh` |
| `src/cinema_blender.blood` | Option validator and deterministic CLI argument builder for the headless Blender Cycles Pixar backend |
| `scripts/pixar_cinema_render.py` | Blender 4.0+ Cycles + AgX stylized 3D cinema renderer with sculpted characters, wet architectural sets, physical DoF bokeh, `PIXAR_RESUME=1`, Pillow TrueType captions (`Layout.BASIC`), and FFmpeg `hqdn3d` muxing |
| `main.blood` | Unified CLI entry point |
| `src/container_tests.blood` | AIV 1.0 container positive/negative & Rust interop tests |
| `src/render_tests.blood` | Single-scene renderer and PNG encoding tests |
| `src/drama_tests.blood` | Drama IR validation, cursor, audio, rig, and pipeline tests |
| `src/bridge_tests.blood` | Semantic patch, CPU QA auto-fix, Bloodshot bridge, and `cinema_blender` tests |

---

## Known Caveats & Roadmap

- **Pre-alpha language & tooling:** Blood (`anomalyco/blood` `v0.0.28`) and Bloodshot (`v0.1.x`) make no backward-compatibility guarantees before `1.0`. Treat this directory as an isolated R&D prototype alongside the production Rust workspace.
- **Ubuntu apt Blender & OIDN:** Ubuntu 24.04's apt `blender 4.0.2` package omits OpenImageDenoise, so low-sample CPU renders retain light Cycles grain even after FFmpeg `hqdn3d`. Installing the upstream Blender binary (with OIDN) or rendering on a GPU at 32–64 spp removes grain completely.
- **Roadmap:**
  - Rigged glTF/GLB character assets with facial blendshapes and cloth sims
  - Generative TTS voice acting with word-level timestamps driving karaoke captions & lip-sync
  - HDRI environment maps and GPU compute acceleration (`wgpu` / WGSL)
  - Optional Rust-side standardization of the `drama-reel-3d` AIV profile
