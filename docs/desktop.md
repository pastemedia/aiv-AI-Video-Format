# Desktop 1.0 release checks

This candidate targets offline 2D authoring, playback and export for trusted
projects. The desktop version and the draft AIV specification have separate
release criteria. Keep originals when testing. Old tools reject new packages.

## Repeatable checks

Build with `cargo build --release --locked`. Run `cargo fmt --all --check`,
`cargo clippy --workspace --all-targets --locked -- -D warnings` and
`cargo test --workspace --release --locked`.

| Command | Coverage |
| --- | --- |
| `python3 tests/desktop_acceptance.py` | Isolated playback folder, source bytes, frame comparison, unchanged assets, corruption rejection, reimport and rebuild. With FFmpeg and ffprobe also verifies all 300 frames of a 1080p MP4. |
| `python3 tests/studio_session.py` | Local server access, stale revisions, recovery after invalid drafts, save and reopen |
| `python3 tests/studio_browser.py` | Project, scene and audio controls, import, media reuse, undo, cancellation, MP4 timing, WAV, source, patch review and stale patch rejection |
| `python3 tests/check_sample.py examples/output/timeline.aiv` | Independent structural, schema and frame table checks |

The browser check uses Python Playwright, Google Chrome or Chromium,
FFmpeg and ffprobe. The independent checker uses jsonschema and zstandard.
CI runs browser and schema checks on Linux. The CLI, Studio API, native
player with dummy devices and archive smoke tests run on all three systems.

## Before promoting to stable

- Verify the final archives and checksums on Windows x64, macOS Arm64
  and Linux x64. Complete a clean offline two-PC Windows transfer with
  a real display and sound device. Check seeking, device changes and
  sustained sync against the plan's 20 ms target over ten minutes.
- Check keyboard navigation, readable focus, screen reader labels, zoom,
  high DPI and recovery after forced shutdown on actual desktops.
- Review decoder resource limits, parser fuzz results, third-party notices
  and the signing and installer process. The candidate is unsigned and
  portable. No installer, file associations or automatic updates are bundled.

A passing automated build alone does not establish these manual results.
See [Studio](studio.md) for media limits and recovery locations.
