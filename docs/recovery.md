# Checking, recovering and measuring an AIV project

Run the commands from the extracted desktop package. On Windows use
`.\aiv.exe` in place of `./aiv`. Keep the original file and work offline.

## Check compatibility

```sh
./aiv validate examples/output/replay.aiv --strict --json
```

Read `compiler` for the writer version and `required_features` for the
capabilities the project uses. Divide the decimal string `duration_ticks`
by 48,000 to get seconds. The result also reports scenes, frames and assets.
A failed check returns a nonzero exit status. Inspect the JSON error before
trying recovery. Strict mode additionally decodes every embedded video frame.

RC18 recognizes the five alpha compiler versions from 0.1 through 0.5
and RC1 through RC18. It checks that features were available to that writer.
Newer compiler versions and unknown required features need a compatible reader.
Changing a version string invalidates the project. Payload hashes detect
damage but do not authenticate the publisher.

## Recover a damaged timeline

```sh
./aiv repair damaged.aiv --out recovered.aiv --json
./aiv validate recovered.aiv --strict --json
```

The compiler reconstructs the instructions (`IRJS`) and scene time map
(`TMAP`) from embedded source. If either payload is damaged or stale, the
command reports the rebuilt chunks and writes a new RC18 file. It verifies
embedded assets, including fonts, and decodes footage before saving.
The original source bytes stay intact. Existing files are never overwritten.

No output is written for a healthy project. Recovery also stops if a header,
index, manifest, source or asset fails verification, a mandatory chunk is
missing, or an extension would be lost. Restore a backup or recompile from
the original inputs in these cases. Opening and playing never attempts repair.

## Measure long projects

```sh
./aiv story examples/focus.json --out timer.aiv
./aiv benchmark timer.aiv --samples 24 --size 960x540 --json
./aiv render timer.aiv --at 7199s --out last.png
```

The timer alternates 25 minutes of work and five minutes of rest four times.
At 2 fps it spans 14,400 frames. The number changes each minute and the rail
tracks elapsed seconds within that minute. Adjust the template layers once
to update all corresponding scenes.

Direct storyboards accept 1 to 1,000 scenes within the combined 24-hour,
4,096-layer, 1 MiB input and 8 MiB expanded source budgets. Directions
remain limited to 100 shots and screenplay to 100 expanded shots.

The benchmark measures project opening separately from CPU frame rendering.
It samples distinct frames evenly across the timeline, including both ends
when there are at least two samples. One sample renders the first frame.
The default is 12 samples at 320×180. The range is 1 to 240, capped by frame
count. Compare median and nearest-rank p95 milliseconds at the same size
on the same machine. These measurements exclude PNG and MP4 encoding,
audio, display and real-time playback scheduling.

## Verify a desktop archive

Compare its SHA-256 against the accompanying `.sha256` file before extracting.
Use `sha256sum -c ARCHIVE.sha256` on Linux, `shasum -a 256 -c ARCHIVE.sha256`
on macOS or `Get-FileHash ARCHIVE -Algorithm SHA256` on Windows. Replace
`ARCHIVE` with the full filename. See [desktop checks](desktop.md) for
platform dependencies and the manual steps remaining before stable release.
