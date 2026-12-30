# Alpha developer reference

The CLI joins seven Cargo crates. aiv-language parses UTF-8 into aiv-ir types.
aiv-assets resolves PNG aliases and selects fonts. aiv-compiler builds the
manifest, time map and scene representation. aiv-container serializes the
chunks. aiv-render-cpu evaluates arbitrary frame times and rasterizes glyph
outlines, images and shapes with tiny-skia and linear-light blending.

Follow [the grammar](../spec/grammar/core.ebnf) and [the example](../examples/sunrise/video.txt).
Each scene must follow the previous one in time. Move times are relative to
their scene and ordered by target. Time is measured in 48,000 ticks per second.
The alpha accepts 1–240 fps, up to 24 hours, canvas sides up to 8192 and
16 megapixels total. Every object needs Center. Shapes and text require
Color. Rectangles and images require Size. Text needs Text and FontSize.
Circles need Radius. Layer defaults to zero. Describe is inert.
Use separate text objects for different scripts. Missing glyphs are errors.

The [schemas](../spec/schemas) document the emitted structures. RFC 0001
sections 3.1–3.4 govern binary layout. The final index is a JSON array.
MANF, SRCE, IRJS and TMAP have IDs 1 to 4. ASST IDs start at 5. The
compiler preserves original source bytes. IR stores bounded numeric ticks,
while manifest and time map use decimal strings. The reader checks headers
and index before retrieving individual payloads. Inspect reads only the
requested metadata chunk. Validate always performs strict verification,
including canonical recompilation and comparison. This is deliberately
version-specific. Files are capped at 256 MiB decoded, assets at 128 MiB,
and each blob at 64 MiB. Larger data needs future segmentation.

JSON output is available for inspect and validate. Exit 0 indicates success.
The CLI groups errors into input (2), validation (3), unsupported features
(4), I/O (5), encoding (6) and resource limits (7). The current parser
reports the source line and column 1. The color patch replaces one RGB
token by scene and object ID. Changing the source invalidates older patches.

FFmpeg receives raw RGBA frames over stdin with an exact rational rate.
Preview uses a temporary file and can take as long as export. This build
does not include audio, general video import, arbitrary SVG, hardware
acceleration, an incremental cache or a native playback scheduler.
