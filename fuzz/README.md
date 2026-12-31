# Fuzz Targets

These `cargo-fuzz` harnesses exercise every untrusted input parser in Omega AIV:

- `container_open` — binary `.aiv` header, chunk table, footer, zstd decompression, and SHA-256 verification.
- `language_parse` — AIV 1.0 text grammar, ticks, expressions, and scene graph validation.
- `assets_decode` — SVG allow-list + `resvg`, JPEG normalization, PNG validation, and `AIVMJ` footage inspection/decoding.
- `audio_parse` — RIFF/WAVE header, chunk bounds, and PCM parsing.
- `story_compile` — storyboard JSON schema/expansion, Cast scripts, and choreography compilation.

Run with nightly Rust and `cargo-fuzz`:

```bash
cargo +nightly fuzz run container_open -- -max_total_time=60
cargo +nightly fuzz run language_parse -- -max_total_time=60
cargo +nightly fuzz run assets_decode -- -max_total_time=60
cargo +nightly fuzz run audio_parse -- -max_total_time=60
cargo +nightly fuzz run story_compile -- -max_total_time=60
```

A deterministic seeded mutation regression suite that exercises the same parser entry points runs in CI under `cargo test --workspace --locked --test conformance`.
