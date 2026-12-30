# Studio quick start

Extract the release archive. Start aiv-studio.exe on Windows, or run
`./aiv-studio` on Linux or macOS. The Rust launcher opens the editor in
your default browser. The browser, compiler and renderer run on your
computer. No sign-in or network connection is needed. Use a current desktop
browser at 960 × 640 or larger.

The launcher also accepts an AIV path or a project folder containing video.txt.
Use `aiv-studio --no-browser` to print the local URL without launching a tab.
Keep the terminal open. One launcher hosts one document. For two independent
projects, launch Studio twice. Save before closing the launcher.

## Make a first edit

1. The Orbit example opens at three seconds. Drag the title to reposition
   it. Drag the small corner handle to resize it. Objects with animated
   scale use the Scale start field and animation keys instead.
2. Select a layer on the left. Use the arrows to change its stacking order,
   duplicate or delete it. Add a circle, rectangle or text. Layer names are
   identifiers and must be unique within a scene.
3. Adjust fill, dimensions, text, rotation, opacity or scale. Press Tab or
   click away to commit fields. Rotation uses degrees. Scale 1 is actual
   size. Opacity ranges from 0 to 1. Changing the center of an animated
   object shifts its entire path.
4. Click a scene or drag the timeline to seek. Click a diamond to jump to
   a key. Use the plus and minus controls to zoom the timeline. Space
   toggles playback. Left and Right step one frame outside text fields.
5. Choose Move, Rotate, Scale or Opacity in Motion. Add animation extends
   the track from its previous endpoint to the playhead, or the scene end
   when the playhead is earlier. Adjust Start, End, End value and easing.
   Times are scene-relative with s or ms suffixes. For Move, use x,y.
6. Open Source to inspect the selected object's block. Edits compile after
   a brief typing pause. Invalid drafts show a diagnostic and keep the last
   good preview. Correct the text or use Revert draft before saving. Undo and
   redo restore previous valid source revisions. History is bounded and
   lives only in the current tab.
7. Use Save AIV or Ctrl/Cmd+S to download a new verified package. Frame
   exports a full-resolution PNG without editor controls. Use the CLI for
   MP4 export. A download request cannot confirm the browser saved the file.

## Projects and media

New starts a six-second scene. The plus sign beside Scenes appends three
seconds. Edit the source to set duration, resolution, project FPS and scene
boundaries. Click the scene row to edit the background and project title.
Import accepts local PNG, restricted SVG and 48 kHz PCM16 WAV files. It
places images in the active scene or adds an audio clip starting at scene
time zero. Click an asset to copy its alias for reuse in Source. Adjust
audio timing, gain and fades there. Unused assets stay in session memory for
undo and are omitted from the saved file.

Studio previews fit within 960 × 640. Playback may drop display frames.
Audio preview mixes up to ten minutes into a local WAV. For longer projects
mute audio for visual preview or open the saved file in the native player.
The editor does not autosave. Closing the browser tab discards unfinished
source drafts. Use trusted files in this experimental release.
