# Alpha developer reference

The CLI shares the desktop compiler and export libraries. aiv-language parses UTF-8 into aiv-ir types.
aiv-assets resolves SVG and PNG aliases and selects fonts. aiv-compiler builds the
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
including canonical recompilation and comparison. The --strict flag also decodes every embedded video frame. This is deliberately
version-specific. Files are capped at 256 MiB decoded, assets at 128 MiB,
and each blob at 64 MiB. Larger data needs future segmentation.

JSON output is available for compile, optimize, inspect, repair, benchmark, story and validate. Exit 0 indicates success.
The CLI groups errors into input (2), validation (3), unsupported features
(4), I/O (5), encoding (6) and resource limits (7). The parser reports 1-based
source lines and columns with typo suggestions and structured JSON diagnostics.
The color patch replaces one RGB token by scene and object ID. Changing the
source invalidates older patches.

FFmpeg receives raw RGBA frames over stdin with an exact rational rate.
MP4 export uses an external encoder. The player reads AIV directly.

## PCM extension in 0.2

The optional pcm_audio feature adds scene-relative Clip instructions. Each
clip uses an asset alias and a half-open interval. Playback starts at the source offset,
which defaults to the first sample. Durations are rounded to ticks like Move.
Up to 32 clips per scene can overlap. The default linear gain is 1 and the
allowed range is 0 to 4. Optional fade durations must fit together in the
interval. A fade of N frames multiplies each frame by its zero-based distance
from the corresponding edge divided by N, capped at 1. Sum in floating point,
round and saturate once to signed 16-bit stereo. Mono maps to both channels.
Silent gaps produce zero samples. Audio-free projects omit the feature and
the audio array. The WAV renderer requires one or more clips.

The decoder accepts RIFF/WAVE format 1, 16-bit little-endian PCM at 48 kHz
with one or two channels. The entire imported file is preserved in ASST.
A WAV shares the asset alias namespace with images. Audio descriptors include
channels, sample_rate and duration_ticks. Each PCM frame is exactly one tick.
WAV output uses a 32-bit RIFF size and a 4096-frame write buffer. MP4 export
with audio uses a temporary uncompressed stereo WAV and the FFmpeg AAC
encoder, so reserve about 11 MiB of temporary storage per minute.

## Graphics and native playback in 0.3

The svg-basic feature preserves original UTF-8 SVG in ASST. The root must
use the SVG namespace. Use groups, paths, polygons, polylines, lines, circles,
ellipses or rectangles with presentation attributes for solid fill, stroke,
opacity and transforms. Convert text to paths. External references, scripts,
style sheets, gradients, filters, images, use and foreignObject are rejected.
The parser disables image loaders and limits SVG to 1 MiB, 8192 XML nodes,
32 ancestor levels and the normal image dimensions. The renderer fits the
SVG viewport to the object's Size and rasterizes directly into the transformed
tile. PNG and SVG use the same alias namespace.

The transform2d feature supports numeric Rotation (default 0), Scale (default
1, range 0.001–100) and Opacity (default 1, range 0–1) on all four object
types. Rotate, Scale and Opacity commands use the scene-relative Move timing
and easing rules. Each track starts at the declared property, must be ordered
and continuous and holds the final value. Degrees interpolate literally,
including full turns. Apply uniform scale, clockwise rotation, translation
to the animated center, then group opacity during linear-light compositing.

The player renders a fixed 960 by 540 CPU preview with aspect fit and a
separate transport strip, scaled to the window. It evaluates frames by index
and can skip display frames under load. For PCM projects the clock counts
samples removed from SDL's bounded queue. Pausing or seeking clears the queue.
Silent projects use a monotonic timer. Video export still uses the full canvas.
Use aiv play FILE --exit-at-end for automated playback.

## Timeline and media in 0.5

The timeline2 feature adds three optional instructions or parameters.

- `Transition: dissolve 500ms` or `Transition: wipe 500ms` requires a
  contiguous preceding scene. Duration must be positive and fit the new
  scene. Freeze the prior scene at its last tick and reveal the new scene
  over the duration using a linear-light blend or left-to-right wipe.
- `Span: 1s 3s 500ms` shows an object from local second 1 up to but
  excluding second 3. The optional source offset defaults to zero. Only
  video accepts a nonzero offset. Motion stays relative to scene start.
- `Clip voice from 1s to 3s offset 500ms gain 1 fade 0ms 100ms`
  reads PCM starting at tick 24000. Both kinds of media must cover the
  requested interval including the offset.

The mjpeg30 feature uses an image object with a video/x-aiv-mjpeg asset.
The descriptor includes size, fps 30 and duration_ticks. ASST starts with
eight ASCII bytes AIVMJPG1, a little-endian u32 frame count N (1–900),
then N+1 little-endian u32 offsets measured from the start of the payload.
Offsets start at 16 + 4N, strictly increase and end at the asset length.
Each range holds one independent JPEG with matching dimensions up to
1280 × 720 and RGB24 decoder output. Frames last 1600 ticks. Select
floor((scene time − span start + offset) / 1600). Validation checks
headers and ranges. Pixel decoding happens on demand.

## Vector styles in desktop RC2

The required feature vector-styles marks optional Form and Gradient
properties. A rect can specify rect, ellipse, pill, triangle, diamond,
hexagon or star as its Form. The centered Size box sets the design
bounds. The star has five outer points and a 45 percent inner radius.
Gradient is the lower #RRGGBB fill endpoint for shapes or text. Color
sets the upper endpoint. The gradient runs between the untransformed
path bounds and follows the object's transform. Without these properties
the stored node and feature list are unchanged. The storyboard front
end expands to regular source before packaging. See [AI authoring](ai.md).

## Hierarchies in desktop RC4

The hierarchy2d required feature covers Object of type group (no paint),
Parent (another object ID in this scene) and Pivot (two pixel offsets).
IR nodes may carry parent and pivot. Omission means a scene root and a
centered pivot. Reject missing parents, cycles and chains over 24 links.

Place the joint at Center in parent space. Subtract Pivot from each
artwork point relative to its center, apply uniform scale and clockwise
rotation, then translate to the joint. Descendants inherit that joint
transform without the artwork offset. Multiply opacity through the chain
and hide descendants outside ancestor spans. Paint in layer order.
Camera, expression and component syntax expands into ordinary tracks and
embedded assets before packaging. Playback requires no storyboard interpreter.

## Effects in desktop RC7

The effects2d required feature covers light, Shadow and the four additional
transition kinds. A rectangle with Form light defines an elliptical
additive light. In normalized local coordinates with radii at 1, the
linear RGB contribution is color × opacity × max(0, 1 − x² − y²)³.
Clamp each channel to 1. A light has no gradient or shadow.

Shadow takes an offset pair, blur radius, RGB color and opacity.
For example, `Shadow: 6,9 10 #000000 0.45` is the AI story default.
Use a visible shape, image or text. Offset and radius are in canvas pixels.
Translate the transformed silhouette by that offset, blur the alpha with
two separable box filters and tint before compositing beneath the object.
The source radius is 0–64. The scaled filter radius is capped at 256.
The renderer charges both tiles against the frame work budget.

Transitions sample the preceding scene's last tick. Slide shifts both
frames left. Iris opens a circle from the center to the output corners.
Blinds reveal eight horizontal bands top to bottom. Fade blends through
black at the midpoint. Incoming animation runs from scene time zero.

Depth is a stable sibling sort before source emission. Parallax compiles
to additional pan groups beneath cameraView. Factor 1 follows the original
pan. Other factors scale camera displacement from canvas center. Particles,
paths and animation presets expand to ordinary objects and tracks.

## Compositing in desktop RC8

The optional `composite2d` feature describes the expanded native project.
The storyboard compiler resolves templates before writing native source.

- A Text layer accepts `Typography: {"align":"left","reveal":"rise","seconds":1}`.
  Styled text uses JSON string escapes for explicit line breaks, with up to
  32 lines and 4096 bytes. Layout uses the final block width throughout
  animation. Glyph clusters animate relative to the layer start.
- A layer can specify `Clip: [100,50,400,300]`, `Mask: window` and
  `Blend: screen`. The canvas rectangle intersects the transformed alpha
  of the named source. Sources must be plain artwork in the same scene
  without masks, shadows or blends. They can be animated and shared.
  Inactive sources hide their targets. The renderer limits mask storage to
  32 MiB. Blending operates in linear light.
- A scene can include `Grade: {"filter":"noir","grain":0.1}`. Grading runs
  after layer composition and before transitions. It excludes the player
  margins. Grain depends on frame and pixel so seeking reproduces the effect.

See [the storyboard guide](ai.md#design-reusable-title-cards) for properties
and [the expanded native source](../examples/output/atlas.txt) for syntax.

## Audio mixing in desktop RC9

The optional `mix_audio` feature extends `pcm_audio`. Append a JSON object
after any offset, gain and fade arguments on the native clip line.

```text
Clip wind from 0s to 6s gain 0.4 fade 100ms 300ms mix {"loop":true,"duck":0.75}
Clip talk from 1s to 3s mix {"voice":true,"pan":-0.2}
```

Missing flags default to false and missing numbers to zero. Loop the source
from offset to its end. Apply fades to the full timeline interval. Positive
pan attenuates left by the specified fraction. Negative pan attenuates right
by its magnitude. Mono is duplicated before applying balance.

Each nonzero-gain voice in the same scene triggers a linear envelope from
zero 1440 samples before its start to one at its start, holding to the end
and falling to zero over 8640 samples. The highest simultaneous envelope
wins. Multiply each receiving clip by one minus its duck value times the
envelope. A voice cannot duck itself. These functions depend only on the
local sample index. Seeking requires no prior mixer state.

## Optional chunks, optimization and headless builds

- **Optional `POST` and `PROV` chunks** (`flags = 0`, non-critical): pass
  `--poster` on `aiv compile` or `aiv optimize` to embed a midpoint poster PNG
  (scaled to fit within 640×360), and `--provenance FILE` to embed a bounded
  UTF-8 JSON object (≤ 1 MiB). Inspect provenance with
  `aiv inspect FILE --provenance` and extract the poster with
  `aiv extract FILE --poster --out poster.png`. Existing validators ignore
  unknown optional chunks while checking their SHA-256 digests.
- **Re-compression presets**: `aiv optimize FILE --preset fast|balanced|max --out OUT`
  validates the input, preserves optional chunks, and re-packs with zstd levels
  3, 9, or 19.
- **Headless CLI build**: the native SDL2 player is gated behind the default-on
  `player` feature in `aiv-cli`. Build without SDL2 using
  `cargo build -p aiv-cli --no-default-features --locked`.
- **Cross-frame renderer cache & fuzzing**: `aiv_render_cpu::Cache` and
  `render_cached` reuse decoded PNGs and parsed SVG trees across frames with
  content-fingerprinted invalidation. Standalone `cargo-fuzz` targets live in
  `fuzz/`, paired with deterministic conformance and seeded mutation tests in
  `crates/aiv-cli/tests/conformance.rs`.

## Cinema 2D extensions in desktop RC56

Five optional required features unlock movie-grade 2D animation while preserving
byte-exact compatibility for all RC1–RC55 documents:

- **`motion2d`**: adds `ScaleX`, `ScaleY`, `ShearX`, `ShearY` properties and
  animation tracks for full 2×2 affine squash-and-stretch and skew, extended
  easing curves (`hold`, `step`, `ease-in`, `ease-out`, `ease-in-out`,
  `overshoot`, `bounce`, and `bezier(x1,y1,x2,y2)`), and per-node/group frame
  quantization (`Step: N` for authentic animation on 2s or 3s).
- **`precomp2d`**: adds `Composite: true` on `group` objects to render nested
  subtrees into isolated offscreen buffers (up to depth 8) with unified group
  opacity, shadows, masks, clips, extended linear-light blend modes
  (`soft-light`, `hard-light`, `darken`, `lighten`, `color-dodge`), animated
  `Blur` tracks, per-node/group `Fx` (`blur`, `glow`, directional alpha-locked
  `rim` light and `shade` cel shadow, `outline`, `tint`), and scene-wide
  cinematic `Grade` (`bloom`, `bloom_threshold`, `bloom_radius`, `temperature`,
  `tint`, and presets `ghibli`, `cinema`, `moonlight`, `golden`, `anime`).
- **`svg-rich`**: extends `svg-basic` with strictly inert local `<defs>`,
  `<linearGradient>`, `<radialGradient>`, `<stop>`, and `<clipPath>` referenced
  only via verified local `url(#id)` fragments. External URLs, scripts, styles,
  `<use>`, `<image>`, and `<foreignObject>` remain rejected.
- **`cel_alpha`**: adds `video/x-aiv-cel` (`AIVCEL01`, `.aivcel`) lossless RGBA
  PNG flipbook sequences with arbitrary rational FPS, looping flag, up to 3600
  frames and 1920×1080 dimensions, random-access cached decoding, and `aiv pack-cel`.
- **`movie_audio`**: allows top-level movie-scoped `Clip` tracks that span scene
  cuts cleanly (musical score, ambient beds, J/L-cuts, cross-scene voice ducking)
  and deterministic stateless DSP in `mix` (`reverb`, `lowpass`, `highpass`,
  `compress`). Safe cinema budgets raise decoded document cap to 512 MiB, asset
  bytes to 384 MiB, and total image pixels to 256 megapixels.
- **`camera3d`**: adds native 3D perspective camera (`Camera3D: {...}` + animated
  `Cam3D` tracks for `x`, `y`, `z`, `yaw`, `pitch`, `roll`, `fov`, `dof_focus`,
  `dof_strength`) and per-node 3D plane transforms (`Z`, `RotX`, `RotY` +
  animated tracks). Layers sort by camera-space depth, project with full 3×3
  homography warping for 2.5D tilted planes, and apply distance-based Depth-of-Field
  blur while preserving byte-exact 2D output when omitted.
- **`mesh3d`**: adds `Object <id> mesh` and inert `model/x-aiv-mesh` (`AIVMESH1`,
  `.aivmesh`) 3D cel/toon triangle meshes (up to 16,384 vertices, 32,768 triangles,
  16 toon materials, 16 MiB cap). Rendered deterministically on CPU with a per-pixel
  Z-buffer, 2-band anime cel shading, rim light, and silhouette/crease ink outlines.
  Built-in anime presets (`pirate-ship`, `island`, `sword`, `treasure-chest`,
  `lantern`, `cube`, `sphere`, `cylinder`, `cone`, `torus`) and Wavefront `.obj`
  imports are available in storyboards (`meshes`), CLI (`aiv gen mesh`), MCP
  (`aiv_gen_mesh`), and Studio.
- **Built-in offline anime generators (baked into standard `.aivcel` / 48 kHz WAV)**:
  - Deterministic Verlet cloth/hair (`cloth`) and cel-shaded anime fluid/FX
    simulators (`fluidFx`: `fire`, `smoke`, `water-splash`, `haki-aura`,
    `speed-lines`, `slash-smear`) bake into lossless `.aivcel` assets.
  - Procedural anime SFX (`sfx` / `aiv gen sfx`, 14 presets) and BPM-locked
    multi-track background score synthesizer (`music` / `aiv gen music`, 5 moods)
    bake into 48 kHz stereo PCM16 WAV.
  - Offline Text-to-Speech (`tts` / `aiv gen tts`, supporting local `piper` /
    `espeak-ng` with 100% offline deterministic Klatt formant fallback) produces
    48 kHz stereo WAV plus automatic anime mouth lip-sync visemes (`closed|A|E|I|O|U`)
    driving `lipSync` mouth layers.
