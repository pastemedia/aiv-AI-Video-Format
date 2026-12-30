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

The storyboard is a silent, asset-free 2D subset. Use Studio for media,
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
