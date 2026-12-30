# Create an editable video with a text model

Use a chat model that can return JSON, including ChatGPT, Gemini, Claude
or a local model. Studio sends nothing to any provider. You choose what
to share. No model is used during compilation or playback.

## First video

1. In Studio, choose **AI story**. Enter a brief such as “A nine-second
   portrait introduction for a mountain trek. Show a rising sun, two
   overlapping hills, a trail of diamonds, then the title First Light.”
2. Choose **Copy prompt** and paste into your model. You can also copy
   [the instructions](model-prompt.txt) and append the brief manually.
3. Paste the response into **Storyboard JSON**, or open the saved JSON
   file. Studio accepts plain JSON or a single Markdown JSON code block.
   **Try example** loads [Solar drift](../examples/story.json).
4. Choose **Preview** to check the whole document and render the midpoint
   of scene one. If validation fails, use **Copy error** and paste it into
   the same conversation. Ask for the complete corrected JSON. Recheck it.
5. **Save reply** keeps the compact JSON for future model revisions.
   **Apply storyboard** replaces the current timeline in one undoable edit.
   Save your existing project first if you want to keep both. Use Play
   to review timing, add local media if desired and choose **Save AIV**.
   **Export** creates an MP4 with FFmpeg installed.

The AIV contains expanded editable source, resolved graphics and required
fonts. The brief and chat are excluded. Keep the JSON separately. Later
visual changes update AIV source, leaving the saved reply unchanged.
Treat imported strings as data. Review text, layout, full timing and any
claims in the generated content before sharing.

## Direct a character in one layer

Choose **Character demo** to load [Hello, Pip!](../examples/hello.json).
For a first experiment, paste this [complete storyboard](../examples/quick-character.json)
into Studio. The camera moves closer while Pip waves and winks.

```json
{
  "title": "Hello",
  "scenes": [{
    "duration": 4,
    "camera": {"keys": [{"at": 4, "zoom": 1.2}]},
    "layers": [{
      "kind": "character",
      "action": "wave",
      "expressions": [{"at": 2, "name": "wink"}, {"at": 2.4, "name": "happy"}]
    }]
  }]
}
```

Choose one action per character layer (`idle`, `wave`, `nod`, `walk`).
The animation spans the layer. Walk cycles in place, so add a `center`
key for travel. Position Pip by the chest and use `scale` for height.
The compiler supplies the SVG parts and joints.

Set `expression` for the opening pose. Each entry in `expressions` replaces
it at a time in seconds from the layer start and holds until the next change.
Choose happy, neutral, blink, wink, surprised, sad, angry or talk. Schedule
the next expression to reopen the eyes after a blink. Talk is an open mouth
pose without automatic lip sync. Use `"kind":"face"` alone on a custom head
or name an artwork entry with `"expression":"asset:smile"` (160 × 80).

### Custom joints and reusable sets

Draw a puppet as separate SVGs in `art`. For a 40 × 120 arm named
`sleeve`, these layers place its shoulder 60 pixels to the right of
the body joint. The hand follows the arm tip through the rotation.

```json
[
  {"kind":"group","id":"body","center":[640,360]},
  {"kind":"image","asset":"sleeve","id":"arm","parent":"body",
   "size":[40,120],"center":[60,0],"pivot":[0,-60],
   "keys":[{"at":1,"rotation":-90}]},
  {"kind":"circle","parent":"arm","center":[0,120],"radius":18}
]
```

A child's center locates its joint relative to its parent's joint.
Pivot measures from the artwork center to its own joint, in pixels.
List nearer layers last. Use a top-level `components` array of objects
with `id` and `layers` to reuse a puppet or a set. Place one using
`{"kind":"component","component":"garden","id":"park"}`.
Local coordinates default to [0,0] and local time starts with the instance.
Reference parents by local ID. A part named tree becomes `park__tree`.
Each copy is editable independently. To revise all copies, edit the JSON
definition and reapply the storyboard.

A scene camera can animate `center` (world point at screen center), `zoom`
and `rotation` (degrees) together or separately. Use scene seconds in its
keys. Extend scenery beyond the frame for pans and rolls. Set
`"fixed":true` on a top-level caption or overlay group to bypass the camera.

## Include generated artwork

Choose **SVG demo** to preview [Paper flight](../examples/flight.json).
A text model can supply an entire illustration as SVG markup. Put it once
in the top-level art list, then animate any number of image layers using
its ID. This complete storyboard places one kite on screen.

```json
{
  "title": "Kite",
  "art": [
    {"id":"kite","svg":"<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 100 100'><path d='M50 0 L90 40 L50 100 L10 40Z' fill='#FF8240'/></svg>"}
  ],
  "scenes": [
    {"duration":4,"layers":[
      {"kind":"image","asset":"kite","size":[160,160],"center":[200,540],
       "keys":[{"at":4,"center":[900,140],"rotation":25}]}
    ]}
  ]
}
```

For a generated still, choose **Add images** and select PNG, JPEG or SVG
files. Studio shows short names derived from the filenames. Copy prompt
includes these names. Describe each image in the brief if the model has
never seen it. The model can use the same image layer syntax with no art
entry. To try the example above with a raster kite, remove the art field
and attach kite.png. You can also use an existing Studio alias. Choose
unique aliases to keep earlier edits recoverable.

**Save reply** stores JSON only. Keep attached files with it. **Save AIV**
embeds referenced artwork for offline playback. Each asset can be extracted
in Studio. SVG and PNG bytes are preserved. RGB and grayscale JPEGs become
PNG without EXIF metadata. Rotate images upright before import. Inline SVG
uses the [restricted geometry subset](alpha.md). Scripts, external links,
embedded images, SVG text, filters, CSS and SVG gradients are rejected.

CLI example for a reply that names local artwork

```sh
aiv story reply.json --assets ./artwork --out movie.aiv --json
```

Put files directly inside the selected directory, named with the exact
alias and one lowercase suffix .png, .jpg, .jpeg or .svg. Use a dedicated
folder of images you intend to share. Only referenced aliases are loaded.
No remote images are fetched. Outputting .txt writes only the expanded
instructions. Use .aiv to keep the media. Studio allows up to 32 attached
files totaling 32 MiB. The original JSON limit still applies to inline art.
Tools can supply small PNGs as a standard base64 string in an art entry's
png field instead of svg. Never ask a language model to guess binary data.

## For agents and automation

The [JSON Schema](../spec/schemas/story.json) describes the accepted
shape. Use the compiler to check semantic constraints such as timing,
font coverage, ID collisions and repeat expansion. Schema support varies
by model. A normal text response works without tool calling.

```sh
aiv story --prompt
aiv story --schema
aiv story --example
aiv story examples/story.json --json
aiv story examples/story.json --out movie.aiv --json
aiv story examples/story.json --out video.txt
aiv validate movie.aiv --strict --json
aiv render movie.aiv --at 4s --out check.png
aiv render movie.aiv --out movie.mp4
```

Use `aiv story - --json` for stdin. With no output option, the command
prints editable source or a JSON validation summary. Errors with `--json`
return a nonzero status and a JSON object containing valid, error and
exit_code. A failed compile leaves existing output untouched. Semantic
paths use zero-based indices. JSON syntax errors report line and column.
Pass back the diagnostic and the relevant layer when requesting a revision.

## Timing and limits

The storyboard supports silent 2D scenes with still images. Use Studio for video,
audio or source-level features. The language reference and an example
are in the prompt. Times round to milliseconds. Scenes are consecutive.
A transition lasts 500 ms or the scene length if shorter. A key time is
relative to its layer's visible start. Each property interpolates from
its own preceding key. Copies shift every center by the same multiple
of step and share an end time. IDs default to scene1, layer1, etc.
Subsequent copies append _2, _3 and so on.

Use at most 1 MiB of input, 8 MiB of expanded instructions, 100 scenes,
4096 expanded layers, 128 copies and 128 keys per layer. IDs are limited
to 64 ASCII bytes and strings to 4096 UTF-8 bytes per title or text layer.
Use the bundled Latin, Bengali, Devanagari or Meetei Mayek fonts and keep
scripts in separate layers. A canvas side may reach 8192 pixels with a
16,777,216 pixel maximum area. Choose an integer frame rate from 1 to 240.
