# Omega AIV — Standalone Blood Prototype & AI Reels Drama Studio (`blood_aiv`)

An experimental, clean-room **Blood (`v0.0.28`)** prototype exploring **2D, 2.5D, 3D, photorealistic path tracing, and multi-shot AI Reels Drama video making** alongside the main Rust workspace on branch `feat/3d-video`.

The existing Rust workspace (`Cargo.toml`, `crates/*`, `spec/*`, `examples/*`, `tests/*`) is completely untouched. This prototype lives entirely in `experimental/blood-aiv/` and implements the native **AIV 1.0** binary container layout from [`spec/rfcs/0001.md`](../../spec/rfcs/0001.md) §3.1–3.4 so it can inspect and strictly verify Rust-generated `.aiv` files as well as pack and render full **9:16 vertical cinematic drama reels** with synchronized 48 kHz stereo audio and H.264+AAC MP4 export.

> **Status & Caveats:** Blood (`anomalyco/blood`) is early **pre-alpha (`0.0.28`)** with no backward compatibility guarantees before 1.0. Treat this directory as an isolated R&D prototype rather than a replacement for the production Rust implementation.

## Requirements

- **Blood `0.0.28`** (`x86-64-v3` or `arm64` Linux / macOS; Windows toolchain is experimental in `0.x`):
  ```sh
  export PATH="$HOME/.blood/bin:$PATH"
  blood --version
  ```
- **FFmpeg** on `PATH` for `--mp4` H.264 + AAC export (optional if rendering PNG sequences + WAV only).
- Zero external Blood packages required — uses only Blood `std` (`std.compress.zstd`, `std.compress.deflate`, `std.crypto.sha256`, `std.hash.crc32`, `std.json`, `std.tasks`, `std.f64`).

## Architecture

| File | Responsibility |
|---|---|
| `src/container.blood` | AIV 1.0 binary container reader, strict verifier (magic, version, alignment padding, single-frame Zstd, SHA-256, JSON `INDX`, budgets), and self-verifying packer |
| `src/math3d.blood` | `Vec3`, `Ray`, deterministic SplitMix64 `Rng`, easing curves, linear/sRGB conversions, ACES filmic tone mapping |
| `src/png.blood` | Self-contained pure-Blood RGBA8 PNG encoder (`std.compress.deflate.deflate_zlib` + IEEE `crc32`) |
| `src/scene.blood` | Inert `@derive(std.Json)` single-scene IR (`2d`, `2.5d`, `3d`, `photoreal`), strict validator, keyframe evaluators, and demos |
| `src/renderer.blood` | Deterministic single-scene renderer (2D AA, 2.5D parallax/DoF, 3D ray-caster, Monte Carlo path tracer) |
| `src/drama.blood` | Multi-shot **AI Reels Drama IR (`DramaReelDoc`)**, strict validator, timeline cursor resolver, AI Director prompt, and flagship 9:16 vertical demos (`rain_betrayal`, `golden_reunion`) |
| `src/rig3d.blood` | Procedural **3D articulated characters** (oriented capsules, trenchcoats, scarves, hair/hoods, expressive brows/eyes/catchlights, animated walk cycles & lip-sync), atmospheric environments (`rain_rooftop`, `neon_alley`, `golden_balcony`, `harbor_pier`, `studio_dark`), and bounding-sphere group culling |
| `src/cinema_render.blood` | **4-core parallel deterministic Cinema PBR/NEE renderer** (`std.tasks.for_n_bounded`) with Dutch-angle roll, handheld shake, thin-lens rack focus, wet puddle reflections, lit city skyline windows, volumetric fog/light halos, and 3D rain streaks |
| `src/postfx.blood` | Edge-preserving bilateral HDR denoiser, separable anamorphic HDR bloom, shot transitions (`cut`, `dissolve`, `dip_black`, `flash_cut`, `whip_pan`), 5 cinema color grade LUTs, radial chromatic aberration, vignette, film grain, and letterbox bars |
| `src/textfx.blood` | Crisp scalable bitmap font, **viral Reels kinetic captions** (speaker badge, rounded pill backdrop, active-word gold karaoke highlight), hook/cliffhanger title cards, and contact sheet compositor |
| `src/audio.blood` | Deterministic **48 kHz 16-bit PCM stereo WAV** drama soundtrack & foley synthesizer (rain bed, `dark_thriller` / `emotional_piano` / `epic_reveal` scores, thunder synced to lightning, sub-bass booms, heartbeats, risers, chimes, dialogue ducking, stereo delay reverb, `tanh` limiter) |
| `src/drama_pipeline.blood` | Full drama frame compositor & AIV 1.0 drama packer (embeds `POST` poster PNG & `ASST` 48 kHz WAV) |
| `src/ai_author.blood` | **Semantic JSON patching engine (`DramaPatchDoc`)** for targeted, fail-closed edits to inert `DramaReelDoc` IR |
| `src/drama_qa.blood` | **Millisecond CPU pre-render QA & auto-fix engine** (framing, camera clipping, actor overlap, focus, fog/exposure, title/caption collisions, W3C flash-safety, PCM audio peak/RMS/clipping) |
| `src/bloodshot_bridge.blood` | **Inert AIV -> Bloodshot Cinema Bridge** emitting idiomatic Bloodshot `v0.1.x` `Scene3D`/OpenPBR film code (`<slug>.blood`), `project` v1 JSON, manifest, and runner script |
| `main.blood` | Unified CLI entry point |
| `examples/*.json` | Validated JSON fixtures for all 4 single-scene modes, both 9:16 vertical drama reels, and semantic patch example (`patch_noir_to_golden.json`) |

## Build & Test

```sh
cd experimental/blood-aiv
blood check
blood lint
blood test --all-reaching
blood build -o blood_aiv
```

## AI Reels Drama Studio Usage

```sh
# Print the AI Director prompt for generating new 9:16 drama reels with any LLM
./blood_aiv drama-prompt

# Export built-in drama reel JSON scripts
./blood_aiv drama-export-demos examples

# Render the flagship 12s 9:16 vertical noir thriller ("THE LAST SIGNAL")
# with 5 shots, wet neon rooftop rain, articulated 3D cast, kinetic captions,
# 48 kHz stereo thriller soundtrack + thunder SFX, contact sheet, AIV 1.0 bundle, and MP4:
./blood_aiv drama-demo rain_betrayal \
  --out-dir out/drama_reel \
  --width 360 --height 640 --fps 24 --samples 4 \
  --contact-sheet out/drama_reel/contact_sheet.png \
  --aiv out/drama_reel/the_last_signal.aiv \
  --mp4 out/drama_reel/the_last_signal.mp4

# Render a custom reel JSON or packed .aiv file (or fast contact-sheet preview only)
./blood_aiv drama-render examples/drama_golden_reunion.json \
  --out-dir out/drama_golden \
  --width 360 --height 640 --samples 6 \
  --contact-sheet out/drama_golden/contact_sheet.png \
  --sheet-only

# Pack & validate a drama reel .aiv container directly
./blood_aiv drama-pack examples/drama_rain_betrayal.json --out out/reel.aiv --force
./blood_aiv validate out/reel.aiv
./blood_aiv inspect out/reel.aiv
```

## Single-Scene 2D / 2.5D / 3D / Photoreal Usage

```sh
./blood_aiv inspect ../../examples/output/sunrise.aiv
./blood_aiv validate ../../examples/output/sunrise.aiv
./blood_aiv pack examples/demo_photoreal.json --out out/photoreal.aiv --force
./blood_aiv render out/photoreal.aiv --at 0.5 --width 640 --height 360 --samples 32 --out out/photoreal.png --force
./blood_aiv demo 2d --at 1.0 --out out/demo_2d.png --force
./blood_aiv demo 25d --at 1.0 --out out/demo_25d.png --force
./blood_aiv demo 3d --at 1.0 --samples 4 --out out/demo_3d.png --force
./blood_aiv demo photoreal --at 0.5 --samples 24 --out out/photoreal.png --force
```

## AI-Native Authoring Loop & Bloodshot Cinema Bridge

Keep `.aiv` containers strictly inert data while letting AI agents self-correct in milliseconds and delegate high-end OpenPBR / glTF / AgX rendering to [Bloodshot](https://github.com/anomalyco/bloodshot):

```sh
# 1. Millisecond CPU pre-render QA (framing, focus, fog, exposure, flash-safety, PCM audio)
./blood_aiv drama-qa examples/drama_rain_betrayal.json --audio --json

# 2. Auto-heal fixable QA warnings/errors and pack a verified inert .aiv
./blood_aiv drama-qa examples/drama_rain_betrayal.json --audio --auto-fix out/healed.json --out-aiv out/healed.aiv

# 3. Apply targeted semantic JSON patches (fail-closed validation)
./blood_aiv drama-patch examples/drama_rain_betrayal.json \
  --patch examples/patch_noir_to_golden.json \
  --out out/patched_reel.json \
  --out-aiv out/patched_reel.aiv \
  --force

# 4. Export inert AIV IR to a Bloodshot v0.1.x bridge bundle
#    (<slug>.blood, bloodshot_project.json, aiv_bloodshot_manifest.json, run_bloodshot.sh, source_reel.json, audio.wav)
./blood_aiv bloodshot-export examples/drama_rain_betrayal.json \
  --out-dir out/bloodshot_export \
  --with-audio
```

## Non-goals & Next Steps

- This prototype keeps all `.aiv` payloads inert and data-only (preserving Omega AIV's offline determinism and security model).
- Future extensions: external voice/TTS track ingestion & forced-alignment word timing, glTF/GLB rigged mesh assets, HDRI environment maps, GPU compute acceleration (`pkg/gpu` / WGSL), and Rust-side profile standardization.
