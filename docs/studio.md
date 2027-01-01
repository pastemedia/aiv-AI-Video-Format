# Studio quick start

Use [AI story](ai.md) to generate an editable timeline from model output.
Select a rectangle to change its Form. Choose Add gradient on text or
a shape to set a second color at its lower edge.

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
   exports a full-resolution PNG without editor controls. Export offers MP4, WAV and editable source. A download request cannot confirm the browser saved the file.

## Projects and media

New starts a six-second scene. The plus sign beside Scenes appends three
seconds. Use Project for canvas size, duration and FPS. Select a scene
and choose Edit scene to change its length. Click the scene row to edit the background and project title.
Import accepts local PNG, JPEG, restricted SVG and 48 kHz PCM16 WAV files. It
places images in the active scene or adds an audio clip starting at scene
time zero. Click an asset to inspect it, extract it, add it again or copy its alias.
Click an audio track name to adjust timing, gain and fades. Unused assets stay in session memory for
undo and are omitted from the saved file.

Studio previews fit within 960 × 640. Playback may drop display frames.
Audio preview mixes up to ten minutes into a local WAV. For longer projects
mute audio for visual preview or open the saved file in the native player.
Closing the browser tab discards unfinished
source drafts. Use trusted files in this experimental release.

## Edit the timeline

Select the iris layer in Orbit. Under Motion, choose **Split at playhead**
inside a Rotate segment. This inserts the current value as a shared key.
Drag its diamond in the Rotate lane to change the timing. Neighboring
segments stay connected. Each smooth segment eases separately after a split.
Drag either end of a layer or audio bar to trim to the project frame grid.
Left trims on non-looping media advance the source offset. Looping clips restart at their configured offset. Trimming a graphic changes
its visibility while its animations keep their original scene timing.

Add a scene directly after the first and select it. Choose dissolve, wipe,
slide, iris, blinds or fade in Transition and set its duration in seconds. The outgoing image
freezes while the new scene plays. Audio follows its own clips. Use
Fade in and Fade out in the Audio dialog (or Source) to soften a cut.

## Import a video

Install FFmpeg and ffprobe on PATH, then use Import with an MP4, M4V,
MOV, WebM or MKV. Use trusted clips of at most 30 seconds and 128 MiB
with each dimension up to 4096 pixels. Studio converts the first video
stream to 30 fps JPEG frames up to 1280 × 720, with a 64 MiB limit
after conversion. Keep your original for full quality. Studio embeds the
converted frames and first audio stream (48 kHz stereo PCM) for offline
playback without FFmpeg. Total session assets are limited to 128 MiB.

The video starts at scene time zero and is trimmed to fit. The audio
uses a separate alias ending in `_audio`. Trim both tracks by the same
amount to maintain sync. Open examples/output/timeline.aiv to try this.

## Recover work

After each valid edit, Studio verifies and replaces a local AIV recovery
copy. Check the status bar for **Autosaved** or a write error. Invalid
drafts and unused imports are excluded. Use **Recover** for the most
recent copy across sessions. Opening or starting another project gives
the next edit a fresh copy. Keep using **Save AIV** for your own files.

Open older copies directly from `~/.omega-aiv/recovery` on macOS and Linux
or `%LOCALAPPDATA%\.omega-aiv\recovery` on Windows. Set `AIV_RECOVERY_DIR`
before launching to choose a different folder. Copies include embedded
media and remain until you delete them. Close Studio before cleanup.

## Desktop release candidate

**Project** edits the title, dimensions, frame rate and total duration.
Use an integer or a fraction such as 30000/1001. Resizing preserves layer
coordinates. Project duration can include blank time after the last scene.
Select a scene in the sidebar for its controls. Edit scene shifts later
scenes when you change its length. Trim any content that would overrun
the new length first. Duplicate, Earlier, Later and Delete update the
timeline and total duration. A scene moved to the beginning or behind a
gap loses its incoming transition. Undo restores the previous source.

**Audio** controls appear when you click the track name. Set the source
offset in seconds, gain from 0 to 4 and fades shorter than the clip in
total or equal to its duration. Duplicate adds an overlapping copy.
Change its start and end to move it. Add to scene reuses a selected
asset from the beginning. Video and audio can be reused independently.
Extract saves embedded bytes, including converted video as .aivmj. For
folder projects put this file in assets under the alias, or use aiv import.

**Source → Review patch** accepts a local version 1 JSON color patch.
Try examples/sunrise/red.json with examples/output/sunrise.aiv. Compare
the original and proposal, then apply or close. Studio rejects patches
whose source hash no longer matches. Apply creates one undoable edit.

**Export** offers H.264 MP4 with AAC when audio is present, a 48 kHz
stereo WAV mix or a UTF-8 source file. Install FFmpeg with libx264 for
MP4. Original uses even project dimensions. Fit presets limit the shorter
side to 720 or 1080 pixels and round dimensions to even numbers.
Studio exports up to ten minutes of WAV or MP4 with a 36,000-frame cap
on MP4. Use the CLI for longer exports. Cancel export stops rendering
at a frame boundary. A browser download starts after encoding succeeds.

## Edit a character

Choose **AI story → Character demo → Preview → Apply storyboard**.
Select pip__rightHand in Layers. Under Hierarchy, follow Parent to the
forearm and edit its rotation to move both parts. Pivot X and Y put the
rotation joint at a pixel offset from the artwork center. Dragging on
the canvas converts screen movement into local coordinates. Changing
Parent keeps the local numbers, so the part may move on screen.

Use a Group layer as a shared joint. Reparent children before deleting
their parent. The camera expands into cameraPan and cameraView groups.
Edit the storyboard for world-space camera values and reusable definitions.
Save the JSON separately before applying it.

## Direct a speaking character

Open **AI story → Voice demo** to load Stella and the sample WAV together.
Choose **Preview**, then **Apply storyboard** and play the scene with audio.
For your own clip, attach a 48 kHz PCM16 WAV with **Add media**.
Use its displayed alias in voice. See the [character guide](ai.md#walk-watch-reach-and-speak)
for path, eye, hand and artwork controls. Save the WAV beside your JSON
for revisions. The saved AIV embeds the audio and generated tracks.

## Stage a conversation

Choose **AI story → Dialogue demo** to load both speakers and recordings.
Preview checks the script and shows the first scene midpoint. Apply the
storyboard and play to hear the dialogue. The source contains WAV clips,
caption layers, mouth shapes, hand keyframes and camera tracks. Save AIV
for offline playback. Keep the JSON and WAVs together for later changes.
See [Direct a conversation](ai.md#direct-a-conversation) for the timing rules.

## Edit lighting and effects

Choose **AI story → Effects demo** and apply Lantern Drift. Select
hero__layer2 in the layer list. Change Blur, Shadow X, Shadow Y,
Shadow color or Shadow opacity to preview the result. Use Add shadow
on another shape, text or image. For a light, add a rectangle, choose
light in Form and adjust its fill, width, height and opacity. Remove any
gradient and shadow first. Use the Transition control on the second scene
to compare reveals. Save the JSON separately to reuse a preset or change a
particle seed. Applying a story expands the effects into editable objects.

## Edit a title sequence

Open **AI story**, choose **Title demo**, preview and apply. Select
**headline** in the layer list. Edit the two lines, adjust **Tracking**
and try **wave** under **Text animation**. Scrub through the first
second to check the reveal. Change **Film filter** and compare the
two scenes. Undo restores the previous settings and source together.

Select the landscape to inspect its mask, clip and blend settings. A mask
source contributes opacity to its targets. Remove the references before
deleting the source. Save the storyboard JSON separately if you plan to
generate more scenes from the same layout.

## Mix the Star Radio demo

Choose **AI story → Audio demo**, preview and apply. Click the first audio
track name. **Loop source** repeats the wind. **Duck** is 0.75, so the
wind drops to a quarter of its level during the two recordings. Try 0
and compare playback. Use **Pan** to position the sound and **Apply audio**
to update the source. Select a recording to inspect **Voice trigger**.

Select a subtitle in the layer manager to edit its wording or trim its
timeline bar. Captions are ordinary text and background layers after
compilation. If you move a recording, move its captions too or adjust
the cue in the storyboard and reapply. Export WAV for the stereo mix
or MP4 for video with AAC audio.

## Direct a scene in Snowline

Open **AI story → World demo**. Preview, then apply the storyboard.
Scrub across 3.5 seconds to check how the two walkers arrive in the
second shot. Select a weather layer to inspect its motion or select a
crowd group to move a spectator. The camera groups contain the generated
pan and zoom tracks.

To change the whole setting, reload the World demo in AI story and
change the landscape from mountains to forest. Try rain and a negative
wind value. Preview again before applying. Save the JSON to retain
the reusable controls. The AIV file holds the expanded editable result.

## Inspect simulated motion in Tide Pool

Open **AI story → Physics demo**, preview and apply. Select **ball**
and scrub through the first two seconds. Look for the rebound on the pier
and the splash around 1.82 seconds. Inspect the generated Move keys.
The pendulum uses **pin**, **bob** and **rod0**. The flag group contains
the animated strips. **pip__torsoMotion** drives the character's upper body.

Save the storyboard JSON before editing. In AI story change the ball's
bounce from 0.78 to 0.3 and preview again. Applying the storyboard
recalculates impacts and splashes and replaces the timeline. Direct edits
to the expanded keys affect only those keys. Undo restores the previous
project in one step.

## Stage a group

Open **AI story → Dance demo**. Preview Ripple, then change the first
scene's `stagger` to 0 to synchronize all three performers. Reorder the
names in `cast` to switch places. Choose **Apply storyboard** to inspect
the joint tracks, scarf and glasses in the generated source. Undo restores
your previous project. Keep a copy of the storyboard JSON to revise the
high-level moves later.

## Direct the Encore cast

Open **AI story → Cast demo**. Preview and apply the storyboard.
Scrub through the first 2.6 seconds to inspect the walk. In the second
shot, select a hand layer and compare its visible span with the next
hand shape. The performers share the same finale routine.

To restyle Mira, reload Cast demo in AI story, change her hair from
bun to bob and change her jacket color using the shirt field. Preview
again and apply. Keep the JSON to reuse the cast and routine. Studio
stores the resulting SVG parts, parent relationships and animation
tracks in the saved AIV.

## Direct a conversation

Choose **AI story → Script demo** to load *The Last Star* with two local
recordings. Choose **Preview**, then **Apply storyboard**. Scrub to 5.2 seconds
to see Pip reply in the reverse shot. Undo restores the previous project.

To write your own scene, put one line per speaker in **Video brief**, such as
`Mira: Ready?` followed on the next line by `Remy: Yes!`. **Use script**
replaces the JSON draft. You can edit the title and [direct individual
shots](ai.md#screenplays) before previewing. Save the JSON to keep those
directions. Apply converts them to editable AIV source and timeline tracks.

## Animate a handoff

Open **AI story → Action demo**. Choose **Preview**, then **Apply storyboard**.
At 2.8 seconds Mira drives through town. At 6.8 seconds both actors touch
the parcel. Scrub backward and forward to check contact. The generated
source contains individual arm rotations and movements for `prop_parcel`.

To try a different prop, reload the demo and replace every `parcel` value
with `ball` in the JSON before previewing. Use the same name across pickup,
handoff and placement. See [screenplay actions](ai.md#screenplay-actions).

## Animate vector artwork

Choose **AI story → Vector demo → Preview** to see Stillwater. Apply the
storyboard and scrub through the four-second shot. Select the ridge group
to move the mountain and its reflection together. Each indexed child is
an embedded SVG with a timed span. The trail starts on the second frame.

Save the storyboard JSON before applying. To revise the shape, edit the
coordinates in `d` and `morph` in the JSON and preview again. Keep the
commands in the same order. See [vector animation](ai.md#vector-animation).

## Preview synchronized movement

Choose **AI story → Run demo → Preview**. Watch Stella and Jo pass each
other in the first two seconds. At three seconds Pip takes a curved path
around the gift while Jo follows Stella. Scrub to the pause at 4.5 seconds.
Choose **Apply storyboard** to inspect the motion paths and shadow layers.

## Preview crossing paths

Choose **AI story → Path demo → Preview**. Scrub Crosswind to 1.5 seconds
to see Stella pass behind Jo, then to 7 seconds to see Pip beside the gift.
Change `Prop gift at 90%` to `Prop gift at 85%` and preview again.
Choose **Apply storyboard** to edit the resulting layers and timeline.

## Preview a walking conversation

Choose **AI story → Walk demo → Preview**. Scrub Promenade from
Stella's entrance to the shared walk at 1.6s. The group gathers at 6.6s
and Pip leaves at 8s. Remove the timed follow cues from the shots recipe
to keep everyone in view. See [walking conversations](ai.md#walking-conversations).

## Preview a group conversation

Choose **AI story → Circle demo → Preview**. Watch Jo turn when Pip
begins speaking. Scrub to 7.4 seconds to see the whole group react.
Replace `Jo congratulates everyone` with `Jo congratulates Pip` and
preview again to compare the reaction shot and the other actors' gestures.
See [group conversations](ai.md#group-conversations).

## Preview a conversation

Choose **AI story → Conversation demo → Preview**. Starlight loads two
recordings. Scrub across the speaker change at 3.225s. Click **Apply
storyboard** to inspect the caption and mouth tracks. For silent playback
with estimated timing, remove the voices field from the recipe.
See [paired dialogue](ai.md#paired-dialogue).

## Preview paired acting

Choose **AI story → Acting demo → Preview**. In Kindness the first scene
shows both actors. The second uses automatic reaction cuts and the last
mixes a wide view with a timed close-up. Change `reassures` to `surprises`
in the support recipe and preview again to see both performances change.
See [paired acting](ai.md#paired-acting).

## Preview camera cuts

Choose **AI story → Camera demo → Preview**. In Spotlight, scrub through
3.4s, 4.1s and 4.8s to see the remote, beacon and Mira's face. Edit the
beacon delay and preview the first automatic sequence again. The last
scene uses explicit camera times that stay fixed when the delay changes.
See [camera direction](ai.md#camera-direction).

## Preview a timed reaction

Choose **AI story → Timing demo → Preview**. Scrub Cascade from 3.4s
(remote) to 4.1s (beacon and room) to 4.4s (Mira). Change the
beacon's `delay` to 1.2 to move its sound, lights, weather and reaction
half a second later. [Timing guide](ai.md#timed-reactions)

## Preview a trigger

Choose **AI story → Switch demo → Preview**. Scrub across three seconds
to see the remote and beacon light up. At five seconds the rain returns.
In **Expand scenes**, inspect the two image layers and their previous
artwork. See [switches and triggers](ai.md#switches-and-triggers).

## Inspect state changes

Choose **AI story → State demo → Preview**. Scrub around 3.75 seconds to
see the lock disappear. At nine seconds the lounge lights come on. Kai
opens the book at 9.75 seconds. See [room states](ai.md#object-and-room-states).

## Pass an object

Choose **AI story → Handoff demo → Preview**. Scrub to four seconds to
inspect both hands on the spare key. The original stays on the display
table. Edit the SVG fill in `art` to recolor both copies. See
[named objects and handoffs](ai.md#named-objects-and-handoffs).

## Carry an object

Choose **AI story → Object demo → Preview**. Scrub to the pickup at two
seconds, the doorway at six seconds and the delivery at ten seconds.
Replace every `gift` with `book` and preview again to change the object.
See [object directions](ai.md#carry-objects-between-rooms).

## Connect rooms

Choose **AI story → Continuity demo → Preview**. Scrub to three seconds
to see Mira rise from her café seat, then to six seconds for the cut
through the doorway. Choose **Expand scenes** to inspect the held pose
in the last shot. See [connected rooms](ai.md#connected-rooms).

## Reuse a room

Choose **AI story → Layout demo → Preview**. Watch Mira and Kai approach
opposite chairs. Change `30%` to `25%` in the booth recipe to move the west
chair in both scenes. See [reusable room layouts](ai.md#reusable-room-layouts).

## Stage a room

Choose **AI story → Indoor demo → Preview** to play After Hours. Scrub
to the café scene to see Mira sit, then to the library to see the door
open. **Expand scenes** shows the navigation targets. See the
[indoor guide](ai.md#indoor-scenes-and-destinations).

## Seat actors and pass a prop

Choose **AI story → Seating demo → Preview**. Scrub through the cut
from sunset to night, then watch the star change hands twice. Choose
**Expand scenes** to edit the recipients individually. See the
[script guide](ai.md#seated-conversations-and-group-handoffs).

## Direct a group

Choose **AI story → Group demo → Preview** for Crew. Watch Zoe enter
from the right before her line. Choose **Expand scenes** to inspect the
three actor IDs, entrance cue and second scene continuation. The
[group guide](ai.md#direct-a-group-conversation) includes a plain script.

## Cast recurring characters

Open **AI story → Profile demo → Preview**. Summit changes clothing
at sunset. Scrub into the night scene to check continuity. Choose
**Expand scenes** to edit the costume assignments or gestures directly.
See [recurring actors](ai.md#recurring-actors-and-costume-changes).

## Preview multilingual dialogue

Choose **AI story → Multilingual demo → Preview** to load Chime with
its two local recordings. **Expand scenes** shows the recording on each
speech action. **Apply storyboard** creates editable caption layers.
For your own Cast JSON, attach matching WAV files before previewing.
See [voice queues and supported scripts](ai.md#mix-scripts-and-attach-voices).

## Compile a Cast script

Choose **AI story → Cast script demo → Preview**. Use **Expand scenes**
to inspect the generated sequence and **Restore directions** to return
to the compact version. To start from plain text, paste the contents of
[keepsake.cast](../examples/keepsake.cast) into **Video brief**, choose
**Use script**, then preview. Keep the script for later revisions.

## Automatic camera shots

Choose **AI story → Auto camera demo → Preview**. Scrub to two seconds
for Pia, four for Kit, seven for the handoff and 8.5 for the reaction.
Apply the storyboard to inspect the generated cameraView and cameraPan
tracks. Keep the JSON to adjust the pace or dialogue timing later.

## Connect actions across scenes

Choose **AI story → Sequence demo → Preview**. Scrub across the cut
at six seconds. Leo still holds the star. Replace the second `pass`
with `wait` and preview again. Leo now keeps it when they step apart.
Apply to inspect the generated tracks. Keep the JSON for editing actions.

## Coordinate a cast

Choose **AI story → Ensemble demo → Preview**. Scrub to six seconds
to see the ball change hands. In the last scene change the walk direction
to `left` and preview again. Apply the storyboard to inspect the joint
and object tracks. Keep the JSON for changing the cast later.

## Walk to a prop

Choose **AI story → Destination demo → Preview**. Move the bench
by changing its first center coordinate from 1080 to 1040 and preview
again. The route and seated pose follow the bench. Apply to inspect
the generated tracks. Keep the JSON to change destinations later.

## Edit a movement sequence

Choose **AI story → Moves demo → Preview** and scrub to two seconds.
Change the jump height and preview again. Keep the four stair steps
aligned with the drawings. Apply the storyboard to inspect the shin
and foot tracks. Save the JSON separately to edit the route later.

## Preview a turn

Choose **AI story → Turn demo → Preview**. Scrub to two seconds for
three views of Rae. At six seconds the walker turns back automatically.
Change a turn time in JSON before applying. After applying, inspect the
timed head drawings under the head group. Keep the storyboard to edit
the original directions.

## Direct a close-up

Choose **AI story → Facial demo → Preview**. Scrub to 0.82 seconds
to see Rae blink as Sol winks. Change the mouth in the aha preset
to smile and preview both actors. Apply the storyboard to inspect
the pupil, brow and lip layers. Keep the JSON to edit shared presets.

## Try a wardrobe change

Choose **AI story → Wardrobe demo → Preview** and scrub past three seconds.
Change the winter hat color and preview both shots to see who wears it.
After applying, select a hat image to inspect its head parent. Save the
storyboard JSON separately to keep the wardrobe definitions editable.

## Build a street

Choose **AI story → Props demo → Preview**. Change the environment seed
to rearrange the buildings or edit the bus color. After applying the
storyboard, select the express image to edit its motion. Keep the JSON
to change the prop design later.

## Preview a focus pull

Choose **AI story → Cinema demo → Preview**. Try changing `focusTo` to 0
to keep the near lantern sharp, or reduce `shutter` to 0 to see the birds
without directional blur. Apply the storyboard and inspect the timed
images under `nearLamp`. Keep the JSON to edit the lens settings.

## Preview a lens move

Choose **AI story → Lens demo → Preview**. Change `focus` to 1.65
to sharpen the distant balloon. Try `lighting` set to `moonlight` and
change the environment time to `night`. Apply the storyboard and inspect
`lensPlane0` and `lead__shade`. Keep the JSON to regenerate the baked images.

## Direct dialogue

Open **AI story → Director demo → Preview**. Change the screenplay style
from `drama` to `comedy` to compare the framing of Sol’s first reply.
On the lighthouse line, try `reaction` set to `joy`. Apply the screenplay
and inspect the cameraView and cameraPan keys in shot4_shift.
Keep the JSON for edits to the dialogue and presets.

## Preview a shape sequence

Choose **AI story → Tween demo → Preview**. Change `heart` to `circle`
in the shared sequence or set Aya’s `wind` to 0. Apply the storyboard
and inspect the image spans under `wish` and the rotation keys on
`aya__tuft`. Keep the JSON to edit the shared shape sequence.

## Preview a drawing as a puppet

Choose **AI story → Puppet demo → Preview**. In Lagoon, change the
`swim` angles to adjust all four fish or set `bend` to 0.08 for calmer
kelp. Apply the storyboard and select `pearl__fin` to inspect its rotation
keys. The plants use timed image layers. Keep the JSON for changes to
the shared definitions. Undo restores the previous source and timeline.

## Work with reusable rigs

Choose **AI story → Rig demo → Preview**. Ramble uses two SVG parts for
a bird and a van with a custom bag. Edit the bird's cycles in the valley
template and preview again. Save the JSON to retain the reusable definitions.
After **Apply storyboard**, inspect bird__wing and camper__bag in the
source. Undo restores the previous timeline. See [rig controls](ai.md#reusable-rigs).

## Preview illustrated characters

Open **AI story → Art demo** and choose **Preview**. Change the top-level
illustration value from `coastal` to `storybook` or `noir` and preview again.
Try changing Nia’s headScale or Sol’s torsoWidth. Choose **Expand scenes**
for camera and timing edits. Save the JSON before applying to keep the
palette editable. **Apply storyboard** generates ordinary layers and SVG
assets. See [illustration palettes](ai.md#illustration-palettes).

## Review automatic shots

Choose **AI story → Story demo → Preview**. Open **6 planned shots** to
review locations, actors, framing and duration. Choose **Expand scenes**
for editable camera and dialogue details. Preview again before applying.
**Restore directions** returns to the brief until you edit the expanded
JSON. Save the compact story separately if you plan to revise it later.

To write your own, type `In the city at night, Mira waits and Jay waves.
Then Mira smiles. Both cheer.` into **Video brief** and choose
**Use directions**. See [story mode](ai.md#story-mode) for supported phrases.

## Write scene directions

Open **AI story → Directions demo**. Choose **Preview** to validate
all three scenes and inspect the first shot. Check any keyword corrections
under the image. **Save reply** keeps the short version.

Choose **Expand scenes** to replace the draft with editable layer JSON.
**Restore directions** brings back the original until you edit the expanded
draft. Preview the edited JSON before applying. Applying updates the
timeline in one undoable edit.

To start your own video, enter `Scene mountains at sunset` in **Video brief**.
On separate lines add `Mira walks right` and `Weather snow`. Choose
**Use directions** and edit the project title. See [supported instructions](ai.md#short-scene-directions).

## Composite video and still sequences

Choose **AI story → Media demo → Preview → Apply storyboard**. Scrub
to 1.45 seconds to compare the main view with the reverse inset.
The arrow indicator is an independent looping SVG sequence.

For your own project choose **Add media** and attach a short video.
Copy prompt includes the local alias. Ask for a named video definition
and a media layer. Review [timing and placement options](ai.md#media-libraries).
Video attachments are silent in this workflow. Add separate WAV audio
if required. Save the JSON and original files to revise trims and speed.
Save the AIV to share a self-contained, seekable copy.
