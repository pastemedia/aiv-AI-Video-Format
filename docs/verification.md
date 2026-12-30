# Sunrise alpha verification

Linux x86-64, AMD EPYC 9V74 virtual machine, four CPU quota, Rust 1.90,
optimized build. Timings include process launch. Five warm runs per operation
except the single FFmpeg export. These are measurements of the small sample
and cannot establish general playback performance.

| Operation | Time |
|---|---:|
| Compile, including first-frame smoke render | 39.7 ms median |
| Strict validation | 14.1 ms median |
| Open, seek to 5 s and encode 1080p PNG | 64.4 ms median |
| Export all 300 frames to H.264 MP4 | 12.14 s |

The generated AIV is 255,136 bytes. The embedded font is the only asset.
FFprobe verified 1920 × 1080, 30/1 fps, 300 frames and 10.000000 seconds.
The five-second frame shows the sun centered at x 960 and y 486.0546875.
These results cover silent video. A clean two-PC offline transfer, GUI playback
and sustained Windows performance remain manual acceptance checks.

Run the integration suite with `cargo test --locked --workspace --release`.
It covers seek equivalence, source preservation, edits, alpha package vectors,
invalid language, PNG aliases, font coverage and the CLI. To independently
inspect the trusted sample, install Python packages jsonschema and zstandard,
then run `python tests/check_sample.py`. This fixture checker is intentionally
limited to small trusted files. Do not use it to validate untrusted media.

## Audio milestone

The 0.2 sync fixture uses a short synthetic noise impulse at frame 45.
The 3-second WAV has 144,000 stereo frames and starts the click at frame
72,000. FFprobe reported 90 video frames and both streams at 3.000 seconds.
The first decoded AAC sample above magnitude 1000 occurred three samples
early in the local FFmpeg test. Lossy audio can exhibit pre-echo and padding.
Run `python tests/check_sample.py examples/output/sync.aiv` to verify the
packaged data independently. The ten-minute test checks offline sample
placement, not real-time playback drift.

## Graphics and player checks

Orbit contains 180 frames at 30 fps. The player preview fixture shows frame
91 at three seconds. Tests cover static and animated properties, malformed
tracks, rejected SVG capabilities, lossless SVG extraction, seeking and frame
stepping. The native smoke test uses dummy SDL audio and video drivers.
Live speaker latency, file dialogs, interactive fullscreen and manual input
still need physical desktop testing.

## Studio

Run python3 tests/studio_session.py after cargo build --release. The test
launches the editor on a private ephemeral port, rejects a foreign origin,
invalid source and stale revisions, then edits Orbit, renders a frame and
reopens the resulting AIV after CLI validation. Rust tests cover noncommitting
drag previews and retaining unused assets for undo. Browser interaction checks
were performed in headless Chromium on Linux.

## RC18 long projects and validation

Local Linux x64 release builds, same example files and machine. Each number
is the median wall time in milliseconds for 12 launches of
`aiv validate examples/output/NAME.aiv --json` per version, including process
startup. Runs alternated the order of the two binaries after two warmups
per version. Strict video decoding was disabled for this comparison.

| Example | RC17 | RC18 |
| --- | ---: | ---: |
| sunrise | 12.78 | 10.66 |
| tarn | 36.20 | 28.72 |
| replay | 49.23 | 32.16 |

One run of `aiv benchmark examples/output/focus.aiv --samples 24 --size 960x540`
measured 17.58 ms to open, 15.31 ms median and 32.67 ms p95 per sampled
CPU frame. This exercises the beginning and end of a two-hour timeline.
Sustained playback and audio sync need separate device tests.
