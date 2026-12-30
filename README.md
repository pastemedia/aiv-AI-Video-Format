# Omega AIV

An experimental offline video compiler for editable, single-file motion graphics.
The alpha packages controlled English instructions, scene data, a timeline and
embedded assets into an indexed binary file. Playback requires no model, API key
or remote media.

[Watch or download the 10-second MP4](examples/output/sunrise.mp4) ·
[Download sunrise.aiv](examples/output/sunrise.aiv) ·
[Read the source](examples/sunrise/video.txt) · [RFC 0001](spec/rfcs/0001.md)

![Sunrise at five seconds, rendered by the CPU backend](examples/output/frame.png)

## Build and try

Install rustup, a C build toolchain (Visual Studio C++ Build Tools on Windows)
and Git. The toolchain file selects Rust 1.90. Run from the repository root.

```sh
cargo build --locked --release
cargo test --workspace --locked --release
```

The CLI is target/release/aiv or target/release/aiv.exe. Put its directory on
PATH for the following examples. Use a fresh output name each time. All writes
refuse to overwrite existing files.

```sh
aiv init morning
aiv compile morning --out morning.aiv --profile core2d
aiv validate morning.aiv --strict --json
aiv inspect morning.aiv --manifest
aiv inspect morning.aiv --scene sunrise --json
aiv inspect morning.aiv --source
aiv render morning.aiv --at 5s --out frame.png
aiv render morning.aiv --size 1280x720 --out morning.mp4
aiv play morning.aiv
```

Open morning/video.txt in a UTF-8 editor. Change the color or motion, then
compile to a new file. Alternatively apply the included patch against the
unchanged example. The source SHA-256 prevents accidental changes to another
revision. A dry run prints the new source and creates no file.

```sh
aiv edit morning.aiv --patch examples/sunrise/red.json --out red.aiv --dry-run
aiv edit morning.aiv --patch examples/sunrise/red.json --out red.aiv
aiv render red.aiv --at 5s --out red.png
```

MP4 requires a local FFmpeg with libx264. Play pre-renders a temporary MP4,
then opens FFplay. Space pauses and the arrow keys seek. No external encoder is
needed for compilation, validation or PNG frames. MP4 output requires even
dimensions. Use trusted sample files only in this experimental build.

## Sound check

[Watch the sync demo](examples/output/sync.mp4) · [Open the audio project](examples/output/sync.aiv) · [Read the source](examples/sync/video.txt)

The click should coincide with the dot crossing the center line at 1.5 seconds.
Try these commands from the repository or an extracted release.

```sh
aiv compile examples/sync --out check.aiv
aiv render check.aiv --out mix.wav
aiv render check.aiv --out check.mp4
aiv extract check.aiv --asset click --out original.wav
```

To use your own recording, import a 48 kHz PCM16 mono or stereo WAV with
`aiv import voice.wav --as voice --project morning`. Inside a scene, use
`Clip voice from 1s to 3s gain 0.8 fade 20ms 100ms` to mix the first two
seconds of the recording. The scene and recording must be long enough.
Audio-only WAV export runs offline without FFmpeg. Video with audio uses
FFmpeg with libx264 and AAC.

## Add an image

Run `aiv import logo.png --as logo --project morning` and insert these lines
before the scene's final End. Width and height are in logical pixels.

```text
Object badge image
  Center: 160, 120
  Size: 200, 100
  Asset: logo
  Layer: 3
End
```

Compile again, then use `aiv extract new.aiv --asset logo --out copy.png`
to recover the embedded PNG. Identical imported bytes share storage.

## Compatibility

This is a draft-format implementation of the omega-2d-alpha1 subset.
Version 0.2 also reads the original silent 0.1 files. The 0.1 reader cannot open the new compiler output. See [alpha details](docs/alpha.md), [test results](docs/verification.md)
and [roadmap](ROADMAP.md). No standard registration or production security claim.
