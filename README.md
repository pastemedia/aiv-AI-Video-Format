# Omega AIV

An experimental offline video compiler for editable, single-file motion graphics.
The desktop release candidate packages controlled English instructions, scene data, a timeline and
embedded assets into an indexed binary file. Playback requires no model, API key
or remote media.

[Watch or download the 10-second MP4](examples/output/sunrise.mp4) ·
[Download sunrise.aiv](examples/output/sunrise.aiv) ·
[Read the source](examples/sunrise/video.txt) · [RFC 0001](spec/rfcs/0001.md)

![Sunrise at five seconds, rendered by the CPU backend](examples/output/frame.png)

## Cinema 2D animation

[Watch The Paper Lantern (720p MP4)](examples/output/cinema_harbor.mp4) ·
[Download cinema_harbor.aiv](examples/output/cinema_harbor.aiv) ·
[Edit the storyboard](examples/cinema_harbor.json)

![The Paper Lantern at two seconds, rendered with pre-comp lighting, rich SVG gradients, cel flame alpha and bloom](examples/output/cinema_harbor.png)

Desktop 1.0 RC56 adds cinema-grade 2D animation primitives while preserving
strict inertness and deterministic offline playback: full 2×2 affine transforms
(`ScaleX`/`ScaleY`, `ShearX`/`ShearY`), cubic Bézier / overshoot / bounce /
step easing, per-character frame stepping (`Step: 2` for animation on 2s),
isolated `Composite: true` pre-composition groups with real-time alpha-locked
rim lighting, cel shading, silhouette ink outlines, glow, rack-focus `Blur`
tracks, extended blend modes, scene bloom & color temperature grading, rich
local SVG gradients and `<clipPath>`, native lossless RGBA `.aivcel` cel
flipbooks (`aiv pack-cel`), and cross-scene movie-level audio with deterministic
reverb, filters and compression.

### AI-native authoring (Gemini, Claude, ChatGPT, MCP & Agent Skill)

Any general-purpose AI can author movie-grade 2D animation directly—either via
copy-paste/Structured Outputs using the compact cinema prompt and JSON Schema
(`aiv story --prompt cinema`, `aiv story --schema`) with high-level macros
(`cinemaStyle`, `lighting`, `rackFocus`), or in a closed visual-feedback loop
via the built-in MCP server (`aiv mcp`), installable Agent Skill bundle
([`skills/omega-aiv/SKILL.md`](skills/omega-aiv/SKILL.md) / `aiv skill --install`),
deterministic spatial/audio linter (`aiv lint`), timestamped contact sheets
(`aiv sheet --overlay`), hash-guarded semantic patching (`aiv patch`),
authoring-time TTS/caption/sprite-sheet ingestion (`aiv ingest voice|sheet`),
and Pro NLE timeline export (`aiv render --out film.fcpxml` / `film.otio` for
Final Cut Pro, DaVinci Resolve, and Premiere Pro). See the
[AI-Native Authoring Guide](docs/ai-authoring.md).

## Experimental 3D, Photoreal & AI Reels Drama Studio (Blood)

On branch `feat/3d-video`, [`experimental/blood-aiv/`](experimental/blood-aiv/README.md) houses a standalone **Blood (`v0.0.28`)** prototype exploring 2D, 2.5D, 3D, photorealistic path tracing, and multi-shot **9:16 vertical AI Reels Drama** authoring alongside the untouched Rust workspace. It keeps `.aiv` containers strictly inert (`spec/rfcs/0001.md` §3.1–3.4) and adds:

- **AI-Native Authoring Loop:** millisecond CPU QA (`drama-qa --audio --json`), fail-closed semantic JSON patching (`drama-patch`), and auto-fix loops.
- **Three Pluggable Render Backends:** a pure-Blood 4-core CPU PBR engine (`drama-render`), a local **Blender 4.0+ Cycles + AgX** Pixar-style 3D cinema backend (`pixar-render`), and a **[Bloodshot](https://github.com/anomalyco/bloodshot) `v0.1.x` cinema bridge** (`bloodshot-export`).
- **Included Vertical Reels:** *LAST TRAIN HOME* (10s romance), *THE LAST SIGNAL* (12s noir thriller), and *BEFORE SUNSET* (7.5s golden-hour reunion).

See [`experimental/blood-aiv/README.md`](experimental/blood-aiv/README.md) for setup, CLI reference, and architecture.

## Crossing paths

Write `Mira crosses Kai for 3s` to swap two neighbors while they speak.
The compiler plans a passing lane and turns their heads as they trade sides.
Try the [short silent example](examples/quick-approach.json) or open **Path demo**
in Studio for [Crosswind](examples/crosswind.json) with recorded voices,
a walk toward a gift and a departure. [Watch Crosswind](examples/output/crosswind.mp4)
or [download the editable movie](examples/output/crosswind.aiv).

## Walking conversations

[Watch Promenade](examples/output/promenade.mp4) · [Open the AIV](examples/output/promenade.aiv) ·
[Edit the recipes](examples/promenade.json) · [Movement guide](docs/ai.md#walking-conversations)

Add `Walk right for 4s` and `Camera group` to an acting scene to track
the cast as they speak. Try **AI story → Walk demo** in Studio.

## Group conversations

[Watch Star Party](examples/output/starparty.mp4) · [Open the AIV](examples/output/starparty.aiv) ·
[Edit the recipe](examples/starparty.json) · [Group guide](docs/ai.md#group-conversations)

Use `Group Mira Kai Jo` after a Scene header. Direct one listener with
`Mira asks Kai: Ready?` or address the whole group with
`Mira asks everyone: Ready?`. Try **AI story → Circle demo** in Studio.

## Paired dialogue

[Watch Starlight](examples/output/starlight.mp4) · [Open the AIV](examples/output/starlight.aiv) ·
[Edit the recipe](examples/starlight.json) · [Dialogue guide](docs/ai.md#paired-dialogue)

Try **AI story → Conversation demo** in Studio. Write `Mira asks Kai: Ready?`
and `Kai answers Mira: Yes!` on separate lines. Recordings are optional.
Without them the actors mouth the lines silently and subtitles show the text.

## Paired acting

[Watch Kindness](examples/output/kindness.mp4) · [Open the AIV](examples/output/kindness.aiv) ·
[Edit the recipes](examples/kindness.json) · [Acting guide](docs/ai.md#paired-acting)

Write `Mira asks Kai` followed by `At 2s Kai answers Mira` in a four-second
scene. Both actors appear, face each other and respond through gestures
and expressions. Try **AI story → Acting demo** in Studio.

## Camera direction

[Watch Spotlight](examples/output/spotlight.mp4) · [Open the AIV](examples/output/spotlight.aiv) ·
[Edit the recipe](examples/spotlight.json) · [Camera guide](docs/ai.md#camera-direction)

Add `Camera auto` to a Continue shot with device changes. The camera
cuts from the remote to the beacon and then to Mira's face. Studio's
**AI story → Camera demo** also shows a manually directed ending.

## Timed reactions

[Watch Cascade](examples/output/cascade.mp4) · [Open the AIV](examples/output/cascade.aiv) ·
[Edit the recipe](examples/cascade.json) · [Timing guide](docs/ai.md#timed-reactions)

Write `At 0.4s Mira presses remote` in a Continue shot. In Cascade the
remote clicks, a beacon lights up 0.7 seconds later and Mira reacts
after another 0.3 seconds. Try **AI story → Timing demo** in Studio.

## Switches and triggers

[Watch Firefly](examples/output/firefly.mp4) · [Open the AIV](examples/output/firefly.aiv) ·
[Edit the JSON](examples/firefly.json) · [Device guide](docs/ai.md#switches-and-triggers)

Choose **AI story → Switch demo**. Write `Mira presses remote` to activate
a tabletop beacon, turn on the room lights and clear the rain.

## Object and room states

[Watch Night Shift](examples/output/nightshift.mp4) · [Open the AIV](examples/output/nightshift.aiv) ·
[Edit the JSON](examples/nightshift.json) · [State guide](docs/ai.md#object-and-room-states)

Choose **AI story → State demo**. Direct a character to unlock a door with
a named key, switch the room lights and open a book.

## Named objects and handoffs

[Watch The Spare Key](examples/output/keyring.mp4) · [Open the AIV](examples/output/keyring.aiv) ·
[Edit the JSON](examples/keyring.json) · [Handoff guide](docs/ai.md#named-objects-and-handoffs)

Choose **AI story → Handoff demo**. Draw a key once with inline SVG, name
two copies and pass one between visitors with `Mira passes spare to Kai`.

## Carry objects between rooms

[Watch Special Delivery](examples/output/parcel.mp4) · [Open the AIV](examples/output/parcel.aiv) ·
[Edit the JSON](examples/parcel.json) · [Object guide](docs/ai.md#carry-objects-between-rooms)

Choose **AI story → Object demo**. Place a gift on a table, send a visitor
to collect it and follow the delivery through a doorway into another room.

## Connected rooms

[Watch Through the Hall](examples/output/crossing.mp4) · [Open the AIV](examples/output/crossing.aiv) ·
[Edit the JSON](examples/crossing.json) · [Continuity guide](docs/ai.md#connected-rooms)

Choose **AI story → Continuity demo**. Use `Continue` to hold visitors in
place or send them to another destination. Connect rooms with a named door
and direct an actor through it across a cut.

## Reusable room layouts

[Watch Rendezvous](examples/output/rendezvous.mp4) · [Open the AIV](examples/output/rendezvous.aiv) ·
[Edit the JSON](examples/rendezvous.json) · [Layout guide](docs/ai.md#reusable-room-layouts)

Choose **AI story → Layout demo**. Place chairs, tables, doors and planters
by name and percentage. Reuse the arrangement across scenes with a recipe.
Up to four actors can walk to separate destinations together.

## Indoor scenes

[Watch After Hours](examples/output/afterhours.mp4) · [Open the AIV](examples/output/afterhours.aiv) ·
[Edit the JSON](examples/afterhours.json) · [Indoor guide](docs/ai.md#indoor-scenes-and-destinations)

Choose **AI story → Indoor demo** in Studio. Use `Scene library at night`
followed by `Mira walks to the door`. The compiler furnishes the room,
plans the walk and animates the door. Try `cafe`, `classroom` or `lounge`
for other settings.

## Seated dialogue and group handoffs

[Watch Roundtable](examples/output/roundtable.mp4) · [Open the AIV](examples/output/roundtable.aiv) ·
[Edit the JSON](examples/roundtable.json) · [Script guide](docs/ai.md#seated-conversations-and-group-handoffs)

Choose **AI story → Seating demo**. Use `They sit.` for automatic chairs,
then `They stand.` before a handoff. With `Cast Ari, Bea, Max`, the line
`Ari gives Max a star.` sends the star through Bea's hands.

## Cast group conversations

[Watch Crew](examples/output/crew.mp4) · [Open the AIV](examples/output/crew.aiv) ·
[Edit the JSON](examples/crew.json) · [Group guide](docs/ai.md#direct-a-group-conversation)

Choose **AI story → Group demo** in Studio. Start a script with
`Cast Ivy, Kai, Zoe`. Use `Zoe enters.` and `They exit.` to direct movement.
Up to six people can share a scene with automatic speaker framing.

## Recurring characters

[Watch Summit](examples/output/summit.mp4) · [Open the AIV](examples/output/summit.aiv) ·
[Edit the script](examples/summit.json) · [Character guide](docs/ai.md#recurring-actors-and-costume-changes)

Choose **AI story → Profile demo** in Studio. Reuse a character profile,
change clothes with `Rae wears winter.` and direct a line with
`Rae (happy, cheer): We made it!` Omit the gesture for automatic acting.

## Multilingual Cast dialogue

[Watch Chime](examples/output/chime.mp4) · [Open the AIV](examples/output/chime.aiv) ·
[Edit the JSON](examples/chime.json) · [Voice guide](docs/ai.md#mix-scripts-and-attach-voices)

Use **AI story → Multilingual demo** in Studio. Chime pairs English voice
clips with Hindi and Bengali captions. Try [Greetings](examples/quick-voice.json)
for a silent example that includes Meetei Mayek.

## Make a video with a text model

Open **AI story** in Studio, describe the video and copy the prompt into
your model. Paste its JSON response into Studio, preview and apply it.
The model supplies a storyboard. Studio builds an editable timeline locally.
**Try example** works offline without a model.

For a short video, paste these lines into **Video brief**. Choose
**Use directions → Preview → Apply storyboard**. This works offline.

```text
Scene forest at sunset
Title Welcome home
Mira waves
Zoom in
```

Choose **Media demo** for *There and Back*. A truck travels forward across
the background and backward in a picture-in-picture replay. One local
clip supplies both views. A separate SVG sequence animates the arrows.
[Watch the MP4](examples/output/replay.mp4) · [Open the AIV](examples/output/replay.aiv) ·
[Read the JSON](examples/replay.json) · [Use your own clip](docs/ai.md#media-libraries)

Choose **Directions demo** for *The long way home*. Preview it and use
**Expand scenes** to edit individual layers and timings.
[Watch the MP4](examples/output/journey.mp4) · [Open the AIV](examples/output/journey.aiv) ·
[Compare directions](examples/journey.json) with [expanded JSON](examples/output/journey.json) ·
[Short model prompt](docs/directions-prompt.txt)

Choose **Vector demo** to watch *Stillwater*. The ridge changes shape
above a lake, its reflection follows, and a curved line draws across the sky.
[Watch the MP4](examples/output/tarn.mp4) · [Open the AIV](examples/output/tarn.aiv) ·
[Read the JSON](examples/tarn.json) · [Animate a path](docs/ai.md#vector-animation)

Choose **Action demo** for *Special Delivery*. A courier changes clothes,
drives through town and hands over a parcel. The compiler positions the actors
and animates their arms. Each action becomes an editable shot.
[Watch the MP4](examples/output/delivery.mp4) · [Open the AIV](examples/output/delivery.aiv) ·
[Read the script](examples/delivery.json) · [Write actions](docs/ai.md#screenplay-actions)

For a conversation, type one line per speaker in **Video brief** and
choose **Use script**. A model can also return this entire project as JSON.

```json
{"title":"Night watch","screenplay":"Mira: Did you see that?\nRemy: A shooting star!"}
```

Choose **Script demo** to preview *The Last Star*. Two recordings set the
timing for the dialogue. An entrance, a reaction and an exit frame the exchange.
[Watch the MP4](examples/output/reunion.mp4) · [Open the AIV](examples/output/reunion.aiv) ·
[Read the script](examples/reunion.json) · [Direct a shot](docs/ai.md#screenplays)

Choose **Cast demo** for Encore. Two performers walk onstage, take a
bow and cheer using a shared routine. Their artwork is generated locally.
[Watch Encore](examples/output/encore.mp4) · [Open the project](examples/output/encore.aiv) ·
[Read the storyboard](examples/encore.json) · [Try a waving character](examples/quick-human.json) ·
[Cast guide](docs/ai.md#direct-a-human-cast)

![Mira and Remy on stage](examples/output/encore.png)

Choose **Physics demo** for Tide Pool. Follow a bouncing ball from
a pier into the water while a pendulum swings and a flag ripples.
[Watch Tide Pool](examples/output/tide.mp4) · [Open the project](examples/output/tide.aiv) ·
[Read the storyboard](examples/tide.json) · [Try a bouncing ball](examples/quick-physics.json) ·
[Physics guide](docs/ai.md#animate-a-physical-scene)

![Tide Pool at one second](examples/output/tide.png)

Choose **World demo** to see Snowline. A camera follows two walkers
through a mountain pass. The next shot keeps their positions, the crowd
and the falling snow.
[Watch Snowline](examples/output/snowline.mp4) · [Open the project](examples/output/snowline.aiv) ·
[Read the storyboard](examples/snowline.json) · [Try a minimal world](examples/quick-world.json) ·
[Environment guide](docs/ai.md#reuse-a-location-across-shots)

![Snowline at one second](examples/output/snowline.png)

Choose **Audio demo** for Star Radio. Two recorded voices, captions and
four built-in effects share one timeline. The wind track dips during speech.
[Watch Star Radio](examples/output/radio.mp4) · [Open the project](examples/output/radio.aiv) ·
[Read the JSON](examples/radio.json) · [Try three pops without attachments](examples/quick-audio.json) ·
[Audio guide](docs/ai.md#mix-sound-and-time-visuals)

Choose **Title demo** to explore Field Atlas. One template creates two
animated title cards with masked landscapes and different color grades.
[Watch the film](examples/output/atlas.mp4) · [Open the project](examples/output/atlas.aiv) ·
[Read the storyboard](examples/atlas.json) · [Try a minimal template](examples/quick-title.json)

![Field Atlas title card](examples/output/atlas.png)

Choose **Effects demo** to see lanterns follow curved paths above a lake.
A shared motion preset rocks each lantern. The foreground trees move faster
than the mountains as the camera pans. Try the [short example](examples/quick-effects.json)
to generate a complete effects scene without external assets.

[Watch Lantern Drift](examples/output/lanterns.mp4) · [Editable AIV](examples/output/lanterns.aiv) ·
[JSON](examples/lanterns.json) · [Effects guide](docs/ai.md#animate-a-scene-with-effects)

![A lantern drifting across a mountain lake](examples/output/lanterns.png)

Choose **Dialogue demo** to watch Stella pass a star to Pip. The camera
follows the speaker. Each line can use plain text, an optional recording
and explicit phonemes. Start with the [short JSON](examples/quick-dialogue.json)
for a fully offline conversation without voice files.

[Watch A star for Pip](examples/output/gift.mp4) · [Editable AIV](examples/output/gift.aiv) ·
[Storyboard](examples/gift.json) · [Dialogue guide](docs/ai.md#direct-a-conversation)

![Stella passes the star to Pip](examples/output/gift.png)

Choose **Voice demo** to see Stella walk, follow a moving star with her eyes
and catch it while speaking. Give a model the [prompt](docs/model-prompt.txt)
and the names of your local artwork and voice files.

[Watch Stella](examples/output/stella.mp4) · [Editable AIV](examples/output/stella.aiv) ·
[JSON](examples/stella.json) · [WAV](examples/stella.wav) · [Character guide](docs/ai.md#walk-watch-reach-and-speak)

![Stella catches a star](examples/output/stella.png)

Choose **Character demo** to preview a waving SVG robot. A [single character
layer](examples/quick-character.json) gives you animated joints and facial
expressions. Add camera keys, fixed captions and reusable sets.

[Hello, Pip! storyboard](examples/hello.json) · [Editable AIV](examples/output/hello.aiv) ·
[Watch the nine-second MP4](examples/output/hello.mp4)

![Pip waves in a garden](examples/output/hello.png)

Models can draw original SVGs directly inside the JSON. For AI-generated
PNG, JPEG and SVG files, select **Add media** before copying the prompt.
Studio includes the names in the prompt and keeps the actual files local.

[Paper flight JSON](examples/flight.json) · [AIV](examples/output/flight.aiv) ·
[Watch MP4](examples/output/flight.mp4)

![Paper flight with reusable SVG layers](examples/output/flight.png)

[Copyable prompt](docs/model-prompt.txt) · [Authoring guide](docs/ai.md) ·
[Storyboard](examples/story.json) · [Editable AIV](examples/output/solar.aiv) ·
[Watch Solar drift](examples/output/solar.mp4)

![Solar drift generated from JSON](examples/output/solar.png)

## Write a two-person screenplay

Choose **AI story → Cast script demo** in Studio, or run
`aiv story examples/keepsake.cast --out film.aiv` to compile plain text.

[Watch Keepsake](examples/output/keepsake.mp4) · [AIV](examples/output/keepsake.aiv) ·
[Script](examples/keepsake.cast) · [Guide](docs/ai.md#write-a-cast-script)

![Nia and Bo at the harbor](examples/output/keepsake.png)

## Automatic camera shots

Choose **AI story → Auto camera demo** in Studio. In Glow, a single
`"camera":{"auto":"balanced"}` frames the speakers, the star as it
changes hands and Kit’s reaction.

[Watch Glow](examples/output/glow.mp4) · [AIV](examples/output/glow.aiv) ·
[Storyboard](examples/glow.json) · [Guide](docs/ai.md#automatic-camera-shots)

![Pia telling Kit about the falling star](examples/output/glow.png)

## Connect actions across scenes

Choose **AI story → Sequence demo** in Studio. Ana hands Leo a star.
The next scene remembers who holds it, so a second `pass` gives it back.

[Watch Relay](examples/output/relay.mp4) · [AIV](examples/output/relay.aiv) ·
[Storyboard](examples/relay.json) · [Guide](docs/ai.md#connect-actions-across-scenes)

![Ana passing a star to Leo](examples/output/relay.png)

## Coordinate a cast

Choose **AI story → Ensemble demo** in Studio. Together shows two
people greeting each other, talking, passing a ball and hugging before
a third joins them on a walk.

[Watch Together](examples/output/together.mp4) · [AIV](examples/output/together.aiv) ·
[Storyboard](examples/together.json) · [Guide](docs/ai.md#coordinate-a-cast)

![Mira and Jay shaking hands](examples/output/together.png)

## Walk to a destination

Choose **AI story → Destination demo** in Studio. In Arrival,
`"goTo":"rest"` sends Rae over a box and up four steps to sit on a bench.
In the next shot she walks to the door and it opens.

[Watch Arrival](examples/output/arrival.mp4) · [AIV](examples/output/arrival.aiv) ·
[Storyboard](examples/arrival.json) · [Guide](docs/ai.md#walk-to-a-destination)

![Rae approaching the mountaintop bench](examples/output/arrival.png)

## Run, jump and climb stairs

Choose **AI story → Moves demo** in Studio. Six timed moves take Rae
over a box, up four steps and into a crouch before standing again.

[Watch Hurdles](examples/output/hurdles.mp4) · [AIV](examples/output/hurdles.aiv) ·
[Storyboard](examples/hurdles.json) · [Movement guide](docs/ai.md#movement-sequences)

![Rae jumping a hurdle on a mountain trail](examples/output/hurdles.png)

## Turn a character around

Choose **AI story → Turn demo** in Studio. Compass shows one character
from three directions, then follows a walk that reverses course.

[Watch Compass](examples/output/compass.mp4) · [AIV](examples/output/compass.aiv) ·
[Storyboard](examples/compass.json) · [Angle guide](docs/ai.md#character-angles)

![Rae in profile, front and back views](examples/output/compass.png)

## Animate a close-up

Choose **AI story → Facial demo** in Studio. Glance uses two shared
reactions, independent pupil movement and timed blinks to tell a silent story.

[Watch Glance](examples/output/glance.mp4) · [AIV](examples/output/glance.aiv) ·
[Storyboard](examples/glance.json) · [Face guide](docs/ai.md#facial-animation)

![Rae grins as Sol looks up in surprise](examples/output/glance.png)

## Dress a cast across shots

Choose **AI story → Wardrobe demo** in Studio. Parade follows three
characters as they swap outfits. Each keeps their own face and build.

[Watch Parade](examples/output/parade.mp4) · [AIV](examples/output/parade.aiv) ·
[Storyboard](examples/parade.json) · [Wardrobe guide](docs/ai.md#wardrobes-and-character-identity)

![Three characters in a blazer, sweater and tunic](examples/output/parade.png)

## Build a street from JSON

Choose **AI story → Props demo** in Studio. Avenue builds the shops,
trees and passing traffic from twelve available prop types. Start with
`{"kind":"prop","prop":"shop","floors":2,"center":[640,360]}`.

[Watch Avenue](examples/output/avenue.mp4) · [AIV](examples/output/avenue.aiv) ·
[Storyboard](examples/avenue.json) · [Props guide](docs/ai.md#props-and-streets)

![A bus and a car passing shops on Avenue](examples/output/avenue.png)

## Pull focus across a lake

Choose **AI story → Cinema demo** in Studio. In Vigil, focus moves
between two lanterns as birds cross the mountains. One SVG supplies
both lanterns and their reflections.

[Watch Vigil](examples/output/vigil.mp4) · [AIV](examples/output/vigil.aiv) ·
[Storyboard](examples/vigil.json) · [Cinema guide](docs/ai.md#cinematic-shots)

![Lanterns reflected on a lake under drifting mist](examples/output/vigil.png)

## Move through layered scenery

Choose **AI story → Lens demo** in Studio. In Ascent, three balloons share
one SVG. Watch the foreground pines move past the distant mountain range
as the camera travels forward.

[Watch Ascent](examples/output/ascent.mp4) · [AIV](examples/output/ascent.aiv) ·
[Storyboard](examples/ascent.json) · [Lens guide](docs/ai.md#perspective-and-focus)

![Balloons crossing sunlit mountains](examples/output/ascent.png)

## Direct a conversation from dialogue

Open **AI story → Director demo** in Studio. In *The last ferry*, the camera
moves to Nia as Sol reveals his surprise. A single screenplay controls
the actors, captions and camera across five shots.

[Watch the short](examples/output/ferry.mp4) · [AIV](examples/output/ferry.aiv) ·
[Screenplay](examples/ferry.json) · [Directing guide](docs/ai.md#direct-a-conversation)

![Nia reacts at sunset on the pier](examples/output/ferry.png)

## Turn a star into a heart

Choose **AI story → Tween demo** to open Gust. A single list of shape
names or SVG outlines drives both glowing shapes. Aya reacts as the wind
moves her ponytail and cape.

[Watch Gust](examples/output/gust.mp4) · [AIV](examples/output/gust.aiv) ·
[Storyboard](examples/gust.json) · [Tween guide](docs/ai.md#tween-shapes)

![Aya and a golden shape at sunset](examples/output/gust.png)

## Animate one drawing

Open **AI story → Puppet demo** in Studio. In [Lagoon](examples/lagoon.json),
one SVG supplies the body, tail and fin of four koi. The tail and fin share
a motion clip. A second drawing bends with the current.

[Watch Lagoon](examples/output/lagoon.mp4) · [Open the project](examples/output/lagoon.aiv) ·
[Minimal JSON](examples/quick-puppet.json) · [Puppet guide](docs/ai.md#animate-one-drawing)

![Orange and cream koi swimming through a turquoise lagoon](examples/output/lagoon.png)

## Animate reusable SVG parts

Choose **AI story → Rig demo** to open Ramble. Start with a cat, dog,
van or windmill. Add your own art to an existing rig or build a new one
from named parts. This example needs no external artwork.

```json
{"title":"Scout","scenes":[{"duration":3,"background":"#FFE5B4","layers":[{"kind":"rig","rig":"dog","center":[250,400],"cycles":5,"keys":[{"at":3,"center":[1030,400],"ease":"linear"}]}]}]}
```

[Watch Ramble](examples/output/ramble.mp4) · [AIV](examples/output/ramble.aiv) ·
[Editable storyboard](examples/ramble.json) · [Rig guide](docs/ai.md#reusable-rigs)

![A camper van, cat and dog pass a windmill](examples/output/ramble.png)

## Illustrate a story with a shared palette

Choose **AI story → Art demo** in Studio. Preview The beacon, then change
`"illustration":"coastal"` to `"illustration":"noir"` and preview again.
The scenery, uniform and custom SVG cap share colors across all four shots.

```json
{"title":"Sailor","illustration":"coastal","characters":[{"id":"Sol","human":{"hair":"quiff","outfit":"sailor","shirt":"{{accent}}"}}],"directions":"In the harbor at sunset, Sol waves."}
```

[Watch The beacon](examples/output/beacon.mp4) · [AIV](examples/output/beacon.aiv) ·
[Editable story](examples/beacon.json) · [Illustration guide](docs/ai.md#illustration-palettes)

![Two illustrated characters at the harbor](examples/output/beacon.png)

## Turn a short story into shots

Try **AI story → Story demo** or paste this into **Video brief** and
choose **Use directions → Preview**.

```text
In the forest at sunset, Mira waves and Jay waits.
Mira says "We did it!"
Jay gasps. Both cheer.
```

Studio plans four shots. Open **planned shots** to review the timing and
**Expand scenes** to edit each cut. The compiler understands a
[small English vocabulary](docs/ai.md#story-mode) offline. Dialogue gets
mouth animation and captions. Supply recordings separately for spoken audio.

[Watch The last signal](examples/output/signal.mp4) · [AIV](examples/output/signal.aiv) ·
[Story](examples/signal.json) · [Expanded scenes](examples/output/signal.json)

![Mira speaks at sunset](examples/output/signal.png)

## Direct a group in a single scene

Open **AI story → Dance demo** for [Ripple](examples/ripple.json).
The compiler stages the cast, fits expressions and joint movement into
the scene, and animates the camera. Use this short project to start.

```json
{"title":"Finale","scenes":[{"duration":4,"choreography":{
  "cast":["Mira","Jay"],"moves":["sway","celebrate","bow"],"stagger":0.18
}}]}
```

[Watch the MP4](examples/output/ripple.mp4) · [Download AIV](examples/output/ripple.aiv) · [Choreography guide](docs/ai.md#choreography)

![Ripple, three performers at sunset](examples/output/ripple.png)

## Long projects and recovery

[Two hours of focus](examples/focus.json) uses two reusable templates across
120 one-minute scenes. [Download the AIV](examples/output/focus.aiv) or
[preview the timer](examples/output/focus.png). Direct storyboards now accept
up to 1,000 scenes. Directions and screenplay keep their existing limits.

Use `aiv validate movie.aiv --strict --json` to check compatibility and
`aiv benchmark movie.aiv` to time sampled frame renders.
[Recovery and performance guide](docs/recovery.md) explains which damage
`aiv repair` can fix and how to preserve the original.

## Omega AIV Studio

**Desktop 1.0 release candidate 55** is available for testing. The format is
still a draft. See [release checks](docs/desktop.md) for remaining work.
In a successful workflow run, download the package for your platform under
Artifacts and extract both the artifact and the archive inside it.

[Desktop builds](https://github.com/pastemedia/aiv-AI-Video-Format/actions/workflows/ci.yml) · [Studio guide](docs/studio.md)

![Orbit open in the local Studio editor](examples/output/timeline.png)

Extract the archive and run **aiv-studio.exe** on Windows or **./aiv-studio**
from a terminal on macOS or Linux. Keep the launcher running while you edit.
It opens a local browser tab with the Orbit example. Click New or Open to
start another project. Drag objects, reorder layers, scrub the timeline and
edit properties or source. Use Project to configure your canvas and frame
rate. Export writes MP4, WAV or source text. Save AIV downloads a validated,
self-contained copy.

Try the [timeline project](examples/output/timeline.aiv) or [watch its MP4](examples/output/timeline.mp4).
Select the iris to drag keyframes, then scrub into the second scene to see
the dissolve and trimmed video. Studio keeps local recovery copies of valid
edits. Install FFmpeg and ffprobe on PATH to import video.

## Native desktop player

[Orbit demo](examples/output/orbit.mp4) · [Download the AIV](examples/output/orbit.aiv) · [Editable project](examples/orbit/video.txt)

![Native player preview at three seconds](examples/output/player.png)

Extract the matching package from [desktop builds](https://github.com/pastemedia/aiv-AI-Video-Format/actions/workflows/ci.yml).
Start **aiv-player.exe** on Windows or **./aiv-player** on Linux and macOS.
Drop an AIV file onto the window, click Open or pass the file path at launch.
Linux requires SDL2 (Debian/Ubuntu package libsdl2-2.0-0). Install Zenity
for a graphical file picker on Linux. Windows and macOS bundle SDL2.
Playback is offline and does not require FFmpeg.

| Control | Action |
|---|---|
| Space or click video | Pause or resume |
| Drag timeline | Scrub |
| Left / Right | Step one frame and pause |
| Home / End | Jump to start or end |
| L / M | Toggle loop or mute |
| F / O | Toggle fullscreen or open file |
| Escape / Q | Quit |

## SVG and motion

Import a self-contained SVG with `aiv import logo.svg --as logo --project morning`.
Use it as an image with an Asset alias and Size. Objects support Rotation
in clockwise degrees, uniform Scale and Opacity from zero to one. These
scene commands animate all three independently around the object's center.

```text
Rotate badge from 0 to 360 from 0s to 6s ease linear
Scale badge from 1 to 1.5 from 0s to 3s ease smooth
Opacity badge from 1 to 0 from 5s to 6s ease smooth
```

## Build and try

Install rustup, a C build toolchain (Visual Studio C++ Build Tools on Windows)
and Git. Install libsdl2-dev on Linux, or CMake on Windows and macOS (for CMake 4, set CMAKE_POLICY_VERSION_MINIMUM=3.5). The toolchain file selects Rust 1.90. Run from the repository root.

```sh
cargo build --locked --release
cargo test --workspace --locked --release
```

The CLI is target/release/aiv or target/release/aiv.exe. Put its directory on
PATH for the following examples. Use a fresh output name each time. All writes
refuse to overwrite existing files.

```sh
aiv init morning
aiv compile morning --out morning.aiv --profile core2d
aiv validate morning.aiv --strict --json
aiv inspect morning.aiv --manifest
aiv inspect morning.aiv --scene sunrise --json
aiv inspect morning.aiv --source
aiv render morning.aiv --at 5s --out frame.png
aiv render morning.aiv --size 1280x720 --out morning.mp4
aiv play morning.aiv
```

Open morning/video.txt in a UTF-8 editor. Change the color or motion, then
compile to a new file. Alternatively apply the included patch against the
unchanged example. The source SHA-256 prevents accidental changes to another
revision. A dry run prints the new source and creates no file.

```sh
aiv edit morning.aiv --patch examples/sunrise/red.json --out red.aiv --dry-run
aiv edit morning.aiv --patch examples/sunrise/red.json --out red.aiv
aiv render red.aiv --at 5s --out red.png
```

MP4 requires a local FFmpeg with libx264. The play command opens the native player. No external encoder is
needed for compilation, validation or PNG frames. MP4 output requires even
dimensions. Use trusted sample files only in this experimental build.

## Sound check

[Watch the sync demo](examples/output/sync.mp4) · [Open the audio project](examples/output/sync.aiv) · [Read the source](examples/sync/video.txt)

The click should coincide with the dot crossing the center line at 1.5 seconds.
Try these commands from the repository or an extracted release.

```sh
aiv compile examples/sync --out check.aiv
aiv render check.aiv --out mix.wav
aiv render check.aiv --out check.mp4
aiv extract check.aiv --asset click --out original.wav
```

To use your own recording, import a 48 kHz PCM16 mono or stereo WAV with
`aiv import voice.wav --as voice --project morning`. Inside a scene, use
`Clip voice from 1s to 3s gain 0.8 fade 20ms 100ms` to mix the first two
seconds of the recording. The scene and recording must be long enough.
Audio-only WAV export runs offline without FFmpeg. Video with audio uses
FFmpeg with libx264 and AAC.

## Add an image

Run `aiv import logo.png --as logo --project morning` and insert these lines
before the scene's final End. Width and height are in logical pixels.

```text
Object badge image
  Center: 160, 120
  Size: 200, 100
  Asset: logo
  Layer: 3
End
```

Compile again, then use `aiv extract new.aiv --asset logo --out copy.png`
to recover the embedded PNG. Identical imported bytes share storage.

## Compatibility

This is a draft-format implementation of the omega-2d-alpha1 subset.
Desktop 1.0 RC55 reads the 0.1 through 0.5 samples and RC1–RC54 files. Older readers cannot open the new compiler output. See [alpha details](docs/alpha.md), [test results](docs/verification.md)
and [roadmap](ROADMAP.md). No standard registration or production security claim.
