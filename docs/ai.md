# Create an editable video with a text model

Use a chat model that can return JSON, including ChatGPT, Gemini, Claude
or a local model. Studio sends nothing to any provider. You choose what
to share. No model is used during compilation or playback.

## Write a Cast script

In Studio, paste the following lines into **Video brief**, then choose
**Use script → Preview**. A model can generate this plain text directly.
Action phrases use a small English vocabulary. Dialogue captions can mix Latin, Devanagari, Bengali and Meetei Mayek.
Use ASCII actor names. Unsupported characters produce a missing glyph error.

```text
Cast Nia and Bo
Scene harbor at sunset
They meet.
Nia (curious): Remember our first voyage?
Bo (sad): I lost my lucky star.
Nia gives Bo a star.
They react.

Scene mountains at night
Bo (surprised): You kept it all this time?
Nia (happy): It always points home.
They part.
```

Use **Expand scenes** to edit the generated actions, duration, environment
and camera. The CLI accepts the same text from a file or standard input.

```sh
aiv story examples/keepsake.cast --out film.aiv
aiv story examples/keepsake.cast --out expanded.json
aiv story expanded.json --out rebuilt.aiv
```

Plain scripts default to the title Screenplay and 30 fps. To specify the
title, frame rate, canvas or custom human characters, put the script in
`directions` as in [Keepsake](../examples/keepsake.json).

- Begin with `Cast Nia and Bo`. Use distinct, case-sensitive AIV IDs. Separate three to six names with commas.
- A location starts with `Scene forest at sunset`. Use forest, harbor,
  mountains, city, library, cafe, classroom or lounge and day, sunset or night. The default is forest by day.
- For dialogue, write `Nia: Hello!` or `Nia (happy): Hello!`. Use up to
  120 characters per line. Emotions are neutral, happy, sad, angry,
  surprised, curious, laugh, sleepy, wink, blink and talk.
- Use `They meet.`, `They wait.`, `They react.`, `They part.` or
  `They shake hands.` on separate lines.
- A handoff such as `Nia gives Bo a ball.` places the ball with Nia from
  the opening shot. To return it, use `Bo gives Nia the ball.`
  Keep one ball, star or box throughout. Handshakes need free hands.
- Each action gets 1.6 seconds. Dialogue uses 0.5 seconds plus 70 ms
  per character, clamped to 1.5–9 seconds. The picture, captions,
  mouth movement and gaze use the same clock. Speech audio is not synthesized.
- Up to 100 beats are accepted, subject to normal project limits.
  A new location or eight beats starts a new scene. The cast and object
  continue across cuts. Use one instruction per line, at most 512 bytes.

The expanded `sequence.actions` array accepts a dialogue object such as
`{"speaker":"Nia","text":"Hi!","emotion":"happy"}` alongside action
names. These entries replace separate scene dialogue. Without recordings,
editing the scene duration rescales all beat lengths proportionally.

## Direct a group conversation

Try [Crew](../examples/crew.json) in Studio or paste this script into
**Video brief** and choose **Use script**.

```text
Cast Ivy, Kai, Zoe
Scene harbor at sunset
Ivy (curious): Did we miss the last boat?
Kai (sad): The dock is empty.
Zoe enters.
Zoe (happy, cheer): Good thing I brought a sail!
Scene harbor at night
Kai (curious): Who knows how to steer?
Ivy (happy): Follow me!
They exit.
```

The cast list fixes the actors' left-to-right order. The compiler reserves
each person's place, scales the group to fit the canvas and keeps positions
across scene changes. Write `Zoe exits.` to send one actor offstage and
`Zoe enters.` to bring her back. Use `They enter.` or `They exit.` for
the whole group. See [Roll call](../examples/quick-group.json).

An actor whose first entrance or exit is an entrance starts offstage,
even when it comes after a location change. Other actors start onstage.
A repeated entrance or exit that changes nobody's position fails, as
does a speech cue for an absent actor. Keep handshakes to two
actors. Use sequences without props for entrances and exits.

Each crossing takes one action beat. In expanded JSON, use
`{"enter":"Zoe"}`, `{"exit":"Zoe"}`, `"enter"` or `"exit"` inside
`sequence.actions`. The automatic camera uses wide shots for crossings
and frames active speakers as shot timing permits. Listeners react in
staggered order. The same costume, gesture and voice settings work across
the group.

## Simultaneous movement

Use the same start time and duration for each participant. Omit the start
time for the first group of moves at zero. Try [The detour](../examples/quick-run.json).

```text
Scene forest at sunset for 6s
Mira runs to 72% for 2s
Kai moves to 33% for 2s
At 2s Mira stops for 1s
At 3s Kai follows Mira for 2s
At 3s Mira curves to 85% for 2s
Mira asks Kai: Coming along?
Kai reassures Mira: Right behind you.
Camera group
```

Mira starts on the left and passes Kai. After a pause Kai follows her to the
right. The compiler selects a lane for each actor, checks the space between
keyframes and moves floor shadows with their owners. The first two moves
can appear in either order. Spoken or silent acting cues define the cast.

- Use `moves to` for walking, `runs to` for longer strides and higher knees,
  or `curves to` for a deliberate arc. Give a whole percentage from 5% to 95%.
- A follower must start behind a moving leader. Followers copy horizontal
  displacement and gait, choosing their own lane. Chains work for up to four
  actors. A cycle or missing leader is an error.
- `stops for` holds the current position for a time slot. Omitted actors
  also stay still. Finish each slot before starting the next.
- Leave room at both ends. The planner tries a straight path and a small set
  of curved lanes around performers and stationary floor props. It checks
  floor space, so silhouettes can overlap. Split a blocked route into shorter
  moves. Separate approaches, crossings and exits from simultaneous routes.
- In expanded JSON, use `blocking` kinds `runs`, `moves`, `curves`, `follows`
  or `stops` with actor, at, duration and value. The value is a percentage,
  the leader name for follows or `here` for stops.

## Independent movement

Use these lines inside `directions` with a pair or a Group.

```text
Scene forest at sunset for 9s
Prop gift at 90%
Mira crosses Kai for 3s
At 3s Kai approaches Mira for 2s
At 5s Mira approaches gift for 2s
Mira asks Kai: Did you see that?
Kai reassures Mira: It's for you.
Camera auto
```

The first acting cue sets the initial pair order. Group order is explicit.
A crossing swaps adjacent actors. One takes a lane farther from the viewer,
so their silhouettes can briefly overlap. For a solo walk use
`Kai moves to 25% for 2s`. Positions use whole percentages of scene width
from 5% to 95%. Approaches stop short of a named performer or a floor prop
(gift, book, cup, apple or box). Use each prop name once. Props stay put.
Use `At 7s Kai departs left for 2s` for a final exit from the outer edge
after reactions. Check the current order after each swap.

Allow up to 12 movement lines per scene. Put formations and group
walks first. If another performer blocks the route, cross that neighbor
before continuing. Allow more time for longer walks. Camera auto frames
the group during individual walks. Camera group tracks them continuously.
In expanded JSON, use blocking kinds `moves`, `crosses`, `approaches` or
`departs` with actor, value, at and duration. Prop targets use the layer ID
`object_<name>` and the bare name in value.

## Walking conversations

Start with [On the way](../examples/quick-walk.json). Movement and
dialogue run on separate tracks. In this example both speakers walk
during their exchange and stop for the final second.

```json
{
  "title": "On the way",
  "directions": "Scene forest at sunset for 5s\nWalk left for 4s\nMira asks Kai: Is it far?\nKai reassures Mira: Just past the trees.\nCamera group"
}
```

[Promenade](../examples/promenade.json) uses three reusable recipes
for movement, recorded dialogue and camera cuts. Its route is

```text
Enter Stella left for 1.6s
At 1.6s Walk right for 5s
At 6.6s Formation close for 1s
At 8s Exit Pip right for 2s
```

- Declare two performers through their first exchange or use
  `Group Stella Jo Pip` for a left-to-right cast of three or four.
- `Enter` brings the outermost actor in from their side starting at zero.
  Untimed speech waits for the entrance. `Exit` moves an outside actor
  off their side after the last reaction. Use one of each per scene.
- A walk translates everyone by 32% of the canvas width. Alternate
  left and right for return trips. The cast starts wide. Formation
  close reduces spacing by 20%. Formation wide restores it.
- Order up to 12 movements by start time. Only synchronized routes may overlap.
  Allow at least 0.4 seconds per movement and 0.24 seconds per walking stride or 0.16 per running stride.
  If a long route exceeds the 128-key leg limit, split it across scenes.
- `Camera group` pans and zooms with the cast. Use timed `Camera follow`
  or `Camera close` cues for individuals, then return to the group.
- Expanded scenes use a `blocking` list. Each entry supplies `at`,
  `duration`, `kind` and `value`, plus `actor` for entrances and exits.
  The compiler moves matching floor ellipses named with the layer ID
  plus `Shadow`, such as `subject0Shadow`.

## Group conversations

Declare three or four people in left-to-right order after the Scene
header. A speaker can address one person or everyone. This complete
[text-only example](../examples/quick-circle.json) needs no assets.

```json
{
  "title":"The lookout",
  "directions":"Scene mountains at sunset\nGroup Mira Kai Jo\nMira asks everyone: See that light?\nJo answers Mira: A ship!\nKai reassures Jo: They found us.\nCamera auto"
}
```

The speaker looks toward the named listener. Others turn toward the
speaker as the conversation changes hands. A named listener gestures
while the others respond with expressions. Addressing `everyone`
staggers the listeners' gestures by 30 ms in group order. With
`Camera auto`, the camera cuts from the speaker to the listener or
opens wide for a shared reaction. Subtitles include the speaker's name.

Use the six [acting verbs](#paired-acting). Omit times on spoken lines
for automatic pacing. Silent gestures after the first turn need an
explicit time. Use at most ten turns per scene. Declare a fresh Group
in each scene. Names must be distinct.
Reserve `everyone` for the target. For two people use [paired
dialogue](#paired-dialogue) without a Group line.

[Star Party](../examples/starparty.json) reuses two recordings and ends
with a silent group celebration. Its recipe works with the declared
names even if you change their positions. In expanded storyboards,
`actingGroup` lists character names and `performances` holds the turns.
To build the demo from the repository root, run

```sh
aiv story examples/starparty.json --assets examples --out starparty.aiv
```

## Paired dialogue

Add a colon and speech after the partner's name. This complete story
animates a [text-only conversation](../examples/quick-talk.json).

```json
{
  "title": "A promise",
  "directions": "Scene forest at sunset\nMira asks Kai: Will you wait for me?\nKai reassures Mira: As long as it takes.\nCamera auto"
}
```

Each line controls a [paired action](#paired-acting), the speaker's
mouth and the subtitle. An untimed line starts after the preceding turn.
Prefix it with `At 3s` to set an exact start. Omit the scene length
to fit the exchange automatically. Use up to 150 characters per line
and 16 turns with the same pair. Put lines in a recipe to reuse them.

[Starlight](../examples/starlight.json) uses the local recordings
[gift.wav](../examples/gift.wav) and [thanks.wav](../examples/thanks.wav).
Run this from the repository root.

```sh
aiv story examples/starlight.json --assets examples --out starlight.aiv
```

Use `"voices":{"Stella":["gift"],"Pip":["thanks"]}` at the story root.
Supply one 48 kHz PCM WAV per spoken line for each listed character, in
order, using the filename without the extension. Silent gestures consume
no clips. Each recording must last 40 ms to 12 seconds. With no recording,
AIV estimates the line length from text and generates no audio. It
approximates mouth shapes from spelling and gates them using recorded
audio levels. It does not transcribe speech or synthesize voices.

The listener responds 0.32s before the line ends, at least 0.65s after
it starts. Allow another 0.75s from the response to the next turn.
`Camera auto` follows these times. Explicit times that overlap are errors.
Expanded scenes store `text` and optional `voice` on performances, with
`fitDialogue` for automatic scene extension. Set scene `captions` to
false in the expanded storyboard to hide subtitles.

## Paired acting

[Kindness](../examples/kindness.json) uses six silent exchanges. A line
names the person who acts first, the action and the partner. The first
person starts on the left. Reversing the names gives the other person
the lead without swapping their positions within the scene.

```json
{
  "title": "A question",
  "recipes": {"exchange":"Mira asks Kai\nAt 2s Kai answers Mira"},
  "directions":"Scene harbor at sunset for 4s\nUse exchange\nCamera auto"
}
```

| Direction | Lead | Partner |
| --- | --- | --- |
| Mira asks Kai | Curious shrug | Surprise, then a neutral expression |
| Kai answers Mira | Points and smiles | Bows and smiles |
| Mira reassures Kai | Opens a hand | Sadness gives way to a smile |
| Kai thanks Mira | Bows | Thumbs up and a wink |
| Mira surprises Kai | Stretches and winks | Shrugs and laughs |
| Kai congratulates Mira | Cheers | Looks surprised and joins in |

The compiler stages both people and aims their gaze at each other's eyes.
The partner responds 0.65s after the lead. With `Camera auto`, the camera
follows the lead and cuts to the partner's reaction. Omit it for a wide
view or use [explicit cuts](#camera-direction). No speech is synthesized.

Use one pair per Scene, up to 16 turns in chronological order.
Leave at least 1.4 seconds per turn, including the final one. Without
an explicit duration the compiler leaves 1.6 seconds after the last cue.
Use a new scene for named furniture or another pair. Save a
sequence in `recipes` and call it with `Use` in any suitable scene.

Expanded storyboards use a scene's `performances` array. For example,
`{"at":0,"actor":"Mira","action":"asks","partner":"Kai"}` addresses
two named human characters with distinct layer IDs and horizontal
positions. Keep their pose, hand, gaze and expression tracks free.

## Camera direction

Use [Spotlight](../examples/spotlight.json) for an event-driven camera.
In a Continue shot, add these two lines or put them together in a recipe.

```text
At 0.4s Mira presses remote
Camera auto
```

The camera uses device activation times and character reactions, so changing
a state delay moves its cut too. It shows a held device at its grip or a
tabletop object at its center. It prefers a reaction over a detail when
the two fall less than 0.36s apart. Leave at least 0.36s between events to
show each one. A pause of 1.8s or more allows a return to wide after 1.2s.
Paired acting also supports automatic cuts. For other scenes direct the camera explicitly.

[This short story](../examples/quick-camera.json) follows a walking visitor.

```json
{
  "title":"A closer look",
  "recipes":{"portrait":"Camera follow Mira\nAt 1.5s Camera close Mira\nAt 2.6s Camera wide"},
  "directions":"Scene cafe for 4s\nPlace chair seat at 65%\nMira walks to seat\nUse portrait"
}
```

| Direction | Framing |
| --- | --- |
| Camera wide | Full canvas |
| Camera follow Mira | Track Mira's upper body |
| Camera close Mira | Track Mira's face |
| Camera group | Track the whole acting cast |
| Camera detail beacon | Frame a stationary object |

Put one instruction per line. Times start at the beginning of the current
scene. The camera starts wide unless directed at zero. Write cuts in time
order and leave each on screen for at least 0.12s. Use up to 32 shots per
scene including any opening wide. Choose automatic cuts, manual cuts or
Zoom separately. Tracking follows position, with constant subject scale
and no rotation. Subjects near a wall may appear off center so the camera
stays inside the canvas.

Expanded storyboards accept `"camera":{"shots":"auto"}` or a shot list
such as `"camera":{"shots":[{"at":0,"view":"close","target":"visitor0"}]}`.
Playback uses ordinary camera tracks and needs no live model.

## Timed reactions

Start with [a two-person signal](../examples/quick-delay.json) or
[Cascade](../examples/cascade.json). In a Continue shot, prefix a
`presses`, `switches` or `sets` instruction with a time in seconds
from the start of the shot. To repeat it, put this entry at the story
root and write `Use pulse` in each Continue shot.

```json
"recipes": {"pulse": "At 0.4s Mira presses remote"}
```

In Cascade the remote clicks and sets the beacon to this state.

```json
"bright": {
  "art": "glowing", "delay": 0.7, "sound": "pop",
  "lights": true, "weather": "clear",
  "react": "surprised", "reactionDelay": 0.3
}
```

| Shot time | What happens |
| --- | --- |
| 0.40s | Remote artwork starts changing and the click plays. |
| 1.10s | Beacon starts glowing, the pop plays, the lights turn on and rain stops. |
| 1.40s | Mira looks surprised. |

Each state's `delay` counts from the command or its parent's activation.
Sibling delays run concurrently. Initial states only choose artwork.
Omitted times default to zero. Sounds are built in (`click`, `pop`,
`whoosh`, `wind`). Add `"reactor":"Kai"` to direct the expression to
another stationary visitor. Otherwise the original operator reacts.
Use neutral, happy, blink, surprised, sad, talk, angry, wink, laugh,
curious or sleepy. The final expression carries into Continue.

Allow at least 0.12s of shot time for each device fade (normally 0.48s).
Schedule reactions before the cut and avoid two reactions for one actor
at the same millisecond. Each device can change once per shot. Use a
new Continue shot to press it again. Expanded stories store these cues
as image crossfadeAt, lightsAt, weatherAt with weatherFrom, audio and
reactions on carried actors. All times are in seconds.

## Switches and triggers

Choose **AI story → Switch demo** or open [Firefly](../examples/firefly.json).
Mira presses a remote. The remote activates a tabletop beacon, which
turns on the room lights and clears the rain. The compiler resolves these
actions before playback, so a player can seek directly to any shot.

The following complete story uses one two-state device.

```json
{
  "title": "Signal",
  "art": [
    {"id":"red","svg":"<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 80 64'><circle cx='40' cy='32' r='30' fill='#EE4957'/></svg>"},
    {"id":"green","svg":"<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 80 64'><circle cx='40' cy='32' r='30' fill='#37DAA3'/></svg>"}
  ],
  "devices": {
    "signal": {
      "initial": "off",
      "states": {
        "off": {"art":"red","lights":false},
        "on": {"art":"green","lights":true}
      }
    }
  },
  "directions": "Scene cafe at night\nLights off\nPlace chair seat at 40%\nMira walks to seat\nMira carries signal\nContinue for 2s\nMira presses signal"
}
```

- Each state names inline SVG or PNG artwork. Use up to 32 devices and
  2–16 states per device. Choose an initial drawing. Initial placement
  leaves the current weather and lighting alone.
- Use a stationary `Continue` shot. Hold the device or walk to its table
  first. `Mira presses signal` toggles two states. `Mira switches signal on`
  and `Mira sets signal to on` select a state by name.
- A state can set `lights` to true or false, choose `weather` from rain,
  snow or clear, or activate another device via `"set":{"beacon":"bright"}`.
  Put every triggered device in the room before the shot. Triggered devices
  may activate others. Each device can change once per shot. A cycle,
  repeated state, missing target or competing lighting or weather changes
  produce an error.
- Effects begin at the cut. Device artwork crossfades over the first
  0.48 seconds. **Expand scenes** shows the outgoing image in
  `crossfadeFrom` and the incoming one in `asset`.
- To reuse the definition, add `"objects":{"first":"signal","second":"signal"}`
  and use the copy names in directions. Each copy retains its own state
  through handoffs and linked doors. See [Twin signals](../examples/quick-switch.json).

## Object and room states

Open [Night Shift](../examples/nightshift.json) or choose **AI story → State demo**.
Mira unlocks a door, walks into a dark lounge and leaves the key on a desk
while Kai opens a book. These are scripted actions baked into the timeline.

```text
Scene library at night for 3s
Place door hall at 76%
Lock hall with key
Mira walks to hall
Mira carries key
Continue for 1.5s
Mira unlocks hall with key
Continue for 1.5s
Mira exits via hall
Scene lounge at night for 3s
Lights off
Place door hall at 14%
Place table desk at 52%
Place chair east at 77%
Mira enters via hall to desk
Kai walks to east
Kai carries book
Continue for 1.5s
Lights on
Mira puts key on desk
Kai opens book
Continue for 1.5s
Zoom in
```

Put these lines in the JSON `directions` string, separated by `\n`.

- Use `Lights off` or `Lights on` in an indoor scene. Continue keeps the
  setting until you change it. A new Scene starts with the lights on.
- Lock a closed door with `Lock hall with key`. The visitor must walk to it
  holding the matching item. Unlock and exit in separate Continue shots.
  For a custom key, use its exact name in the lock, carry and unlock lines.
  The visitor keeps the key.
- Use `Mira opens book`, `Mira closes book`, `Kai opens box` or
  `Kai closes box` in a Continue shot while the visitor holds the item
  and stands or sits still. The illustration changes halfway through the
  shot. Open and closed states follow each copy through placements,
  handoffs and linked entrances.
- Try [Lunch break](../examples/quick-state.json) for `Ari eats apple`
  and `Mira drinks cup`. The apple disappears. The empty cup can still
  change hands but cannot be drunk from again.
- Use stock items or named copies for open, close, eat and drink actions.
  The compiler does not infer alternate drawings for arbitrary SVGs.
  Keep one action per item in each shot. Room lighting and locks last
  through Continue shots. Returning via a new Scene creates a fresh room.

## Named objects and handoffs

Choose **AI story → Handoff demo** or open [The Spare Key](../examples/keyring.json).
Two brass keys share one inline SVG. The original stays on display as
Mira passes the spare to Kai. Kai carries it into the lounge.

```json
{
  "title": "Two tokens",
  "art": [
    {"id":"token","svg":"<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 80 64'><circle cx='40' cy='32' r='30' fill='#FFBA32'/><circle cx='40' cy='32' r='19' fill='#127F84'/></svg>"}
  ],
  "objects": {"first":"token","second":"token"},
  "directions": "Scene cafe\nPlace table desk at 12%\nPlace chair west at 41%\nPlace chair east at 59%\nPlace first on desk\nMira walks to west\nKai walks to east\nMira carries second\nContinue for 2s\nMira passes second to Kai\nContinue for 1s"
}
```

- Use an inline art ID directly for a single item. To create distinct copies,
  map up to 64 names to artwork IDs or stock names in `objects`. For example,
  `"objects":{"novel":"book","atlas":"book"}` creates two independent books.
  Introduce each copy with `Place` or `carries`.
- Names are case-sensitive and start with a letter. Use up to 57 ASCII
  letters, digits, underscores or hyphens. The stock names `book`, `cup`
  and `gift` are reserved. Use an 80 by 64 viewBox for small SVGs. Inline
  PNG artwork also works. The usual artwork validation rules apply.
- Use a separate `Continue` shot for a pass. The giver must own the item
  and the recipient must have an empty hand. Both stay in place and face
  each other. Chairs at 41% and 59% work on the default 16:9 canvas.
  If visitors are too far apart, move their chairs closer.
- **Expand scenes** shows `heldBy` and `passTo` on one image layer. The two
  visitors reach for the same item. The recipient keeps it across subsequent
  shots and linked entrances. Other copies stay where they were placed.

## Carry objects between rooms

Choose **AI story → Object demo** or open [Special Delivery](../examples/parcel.json).
Mira collects a gift at the library counter, takes it through a door and
leaves it on a table in the lounge.

```text
Scene library at sunset for 2s
Place table counter at 29%
Place door hall at 84%
Place gift on counter
Mira walks to counter
Continue for 1s
Mira takes gift from counter
Continue for 3s
Mira exits via hall
Scene lounge at night for 3s
Place door hall at 16%
Place table desk at 70%
Mira enters via hall to desk
Continue for 1s
Mira puts gift on desk
Continue for 1s
Zoom in
```

Put these lines in the JSON `directions` string, separated by `\n`.

- Choose `book`, `cup`, `gift`, `key`, `box` or `apple`. Each name identifies a single object.
  Start on a named table with `Place cup on desk` or in a visitor's hand
  with `Kai carries book`. Give the visitor a named destination in the scene.
- After walking to a table, use a separate `Continue` shot for the transfer.
  Write `Kai takes cup from desk` or `Kai puts book on desk`. Keep the
  visitor still for this shot. Each visitor and table can hold one object.
- Continue retains the object in its current location. A held object follows
  its visitor through a matching exit and entry. A fresh Scene clears table
  contents and any inventory without a linked visitor. To transfer an object
  between visitors, have one put it down and leave the table before the
  other arrives to collect it.
- **Expand scenes** exposes an editable prop. `heldBy` names the routed
  visitor layer. For a stationary pickup or placement, `exchange` is
  `take` or `put` and `center` is the object's resting point. The compiler
  generates the arm animation and the object's path for offline playback.

## Connected rooms

Choose **AI story → Continuity demo** or open [Through the Hall](../examples/crossing.json).
Mira sits in the café, stands up, walks through a door and takes a seat
in the library. The last shot holds her seated pose during a zoom.

```text
Scene cafe at sunset for 3s
Place chair booth at 32%
Place door hall at 83%
Mira walks to booth
Continue for 3s
Mira exits via hall
Scene library at night for 3s
Weather rain
Place door hall at 17%
Place chair nook at 71%
Mira enters via hall to nook
Continue for 2s
Zoom in
```

Put these lines in the JSON `directions` string, separated by `\n`.

- Use `Continue` after a Scene with named furniture. It inherits the room,
  lighting, weather, open doors and visitors. Use `Continue at night for 2s`
  to change lighting, or `Weather clear` to stop rain. Titles and camera
  moves belong to individual shots.
- Omit actors who stay put. A visitor can walk to a different free destination
  or exit through a door. A seated visitor stands up first. Keep routes
  clear of other actors. The compiler checks destinations, not path crossings.
- To connect rooms, place a door with the same name in both Scenes. Use
  `Mira exits via hall` and then `Mira enters via hall to nook` in the
  immediately following Scene. The door may be on the opposite side.
  The connecting cut uses the open doorway as the new starting point.
  Omit the entry to let a character leave the story.
- **Expand scenes** emits `carry` for stationary visitors. A moving visitor's
  `resumeFrom` names the previous routed layer and overrides the proposed
  starting center and scale. Use `exitDoor` with a door target to walk through
  it, and `openDoor` on a door prop to start open. All poses and positions
  compile into the timeline for offline seeking.

## Reusable room layouts

Choose **AI story → Layout demo** or open [Rendezvous](../examples/rendezvous.json).
The booth stays in place when the light changes. The second scene swaps the
two actors' destinations.

```json
{
  "title": "Rendezvous",
  "recipes": {
    "booth": "Place chair west at 30%\nPlace table desk at 50%\nPlace chair east at 70%"
  },
  "directions": "Scene cafe at sunset for 4s\nUse booth\nMira walks to west\nKai walks to east\nScene cafe at night for 4s\nWeather rain\nUse booth\nKai walks to west\nMira walks to east"
}
```

- Use `Place chair west at 30%` directly in a library, cafe, classroom or lounge
  scene or put the placements in a recipe and call `Use booth` in each scene.
  The first placement replaces the default floor furniture, including the door.
- Choose `chair`, `table`, `door` or `planter`. Give each piece a unique,
  case-sensitive identifier up to 50 bytes. Position up to six pieces by
  their centers, measured from the left edge. Use whole percentages from
  10 to 90 with at least 12 percentage points between centers.
- Send up to four actors to distinct named destinations after placing them.
  Use `Mira walks to west` without “the”. Chairs seat visitors and doors open.
  Actors stop beside tables and planters. Keep other subject commands in
  separate scenes. Titles, weather and zoom still work.
- Each visitor approaches from the roomier side of their own section of floor.
  Leave more space around a destination for a longer walk and a larger actor.
  A new Scene stages fresh entrances. Use [Continue](#connected-rooms)
  to retain the visitors and furniture.
- **Expand scenes** emits `customFurniture: true` to suppress the default
  floor props. Edit the generated `item_west` prop and the visitor's `goTo`
  in the expanded JSON, or adjust percentages in the recipe and expand again.

## Indoor scenes and destinations

Use `library`, `cafe`, `classroom` or `lounge` wherever you would use
`forest` in a scene header. For example, give a model the following
[After Hours](../examples/afterhours.json) pattern.

```json
{"title":"Closing time","directions":"Scene library at night for 4s\nWeather rain\nMira walks to the door"}
```

In Scene commands, use one actor for a walk to furniture. You can also
use a title, subtitle, weather or zoom. The compiler sets the actor's
starting position, scale and destination.

| Direction | Expanded target | Result |
| --- | --- | --- |
| `Mira walks to the chair` | `roomSeat` | Add a chair, walk to it and sit down. |
| `Mira walks to the table` | `roomTable` | Stop next to the table. |
| `Mira walks to the door` | `roomDoor` | Stop beside the door and open it. |

For dialogue, use a Cast script such as [A quiet evening](../examples/quick-room.json).
Use `They sit.` for a group. A scene with three or more character layers
leaves out the side table and planter for extra space unless the table
is requested as a destination.

In full JSON use an environment such as
`{"id":"reading","landscape":"library","time":"sunset","seed":7}`.
Set `"environment":"reading"` on each scene. Use the target IDs above
with `goTo` on a character with a starting center. Place the actor to
the left of the door or to the right of the table or chair. Keep the
chair for a single occupant. The default floor is 83% of the canvas height.
The route planner works in side view and needs clearance for walking.

Reserve `roomView`, `roomWalls`, `roomPlant`, the three destination IDs
and `roomDoor__open1` through `roomDoor__open6` for generated layers.
Weather appears outside the window. The seed keeps the skyline and
book arrangement consistent. The furniture drawn on the wall is scenery.

## Seated conversations and group handoffs

Try [Roundtable](../examples/roundtable.json) or
[Save a seat](../examples/quick-seat.json). In Studio, choose **AI story →
Seating demo** to see three actors sit, talk and pass a star.

```text
Cast Ari, Bea, Max
Scene forest at sunset
They sit.
Ari (curious): Who found the star?
Bea (happy): Max did!
Scene forest at night
They stand.
Ari gives Max a star.
Max (happy): Let's put it back in the sky!
```

- Use `Bea sits.` or `Bea stands.` for one actor. `They sit.` and
  `They stand.` affect everyone onstage. At least one actor must change
  posture. The compiler adds a chair behind each participating actor.
  A continued scene keeps the seated pose until the actor stands.
- Stand everyone up before moving or exchanging a prop. Use a new scene
  to reposition chairs. To walk to a specific chair or bench in a custom
  set, use `goTo` on a character layer.
- In a group, listeners look toward the speaker. The speaker looks at a
  nearby listener. The gaze shifts toward the recipient during a handoff.
- Give one star, ball or box to anyone in the cast. In this example the
  star goes from Ari to Bea and then from Bea to Max. Each step takes
  one beat. The holder and object carry across automatic cuts. Only the
  current holder can give it away.
- In expanded JSON use `"sit"`, `"stand"`, `{"sit":"Bea"}` or
  `{"stand":"Bea"}` in `sequence.actions`. For groups specify adjacent
  recipients in order, for example `[{"pass":"Bea"},{"pass":"Max"}]`.
  Supply the prop layer ID in `sequence.object` and the original holder
  in `sequence.owner`. Pairs can still use `"pass"`.

## Recurring actors and costume changes

[Twins](../examples/quick-profile.json) shares one appearance between
two roles. [Summit](../examples/summit.json) follows two friends across
three scenes with a change of clothing at sunset.

```json
{
  "title":"The climb",
  "profiles":{"artist":{"hair":"puffs","skin":"#BC7048","shirt":"#197D7C"}},
  "characters":[{"id":"Rae","profile":"artist"}],
  "wardrobes":[{"id":"snow","outfit":"sweater","shirt":"#7351AF","hat":"beanie"}],
  "directions":"Cast Rae and Sol\nScene forest at day\nRae: Ready?\nScene mountains at sunset\nRae wears snow.\nRae (happy, cheer): We made it!"
}
```

- Copy the `profiles` object into another storyboard to keep a cast
  library offline. Each of up to 128 entries takes the same fields as
  `human`. Include referenced wardrobes and artwork too. A character
  selects one of `profile`, `human` or `parts`. Profiles are copied per role,
  so dressing one twin leaves the other unchanged.
- Put `Rae wears snow.` before the scene's first action or line. Change
  each actor at most once per scene. Costumes persist across location
  changes and automatic cuts. Use `Rae wears default.` to restore her
  original outfit. In expanded scenes, set `"costumes":{"Rae":"snow"}`
  inside `sequence`. The key `default` is reserved for resetting clothing.
- The compiler selects quiet movement for sad or sleepy lines, a questioning
  gesture for curiosity, and a cheer for surprise or laughter. Otherwise
  a question mark selects ask, an exclamation mark selects cheer and
  ordinary speech selects explain. The listener reacts partway through
  the line. An actor holding a prop gestures with the free arm.
- Override any line with `Rae (happy, quiet): Look at that sky.` or set
  `"gesture":"quiet"` on an expanded speech action. Choose `ask`,
  `explain`, `cheer`, `quiet` or `still`. Still suppresses body gestures
  while retaining facial animation, dialogue timing and lip movement.

## Mix scripts and attach voices

Try [Greetings](../examples/quick-voice.json) with no recordings or
[Chime](../examples/chime.json) with two English recordings and bilingual
captions. Supply your own translations. The compiler does no translation,
speech synthesis or speech recognition.

```json
{"title":"Welcome","voices":{"Nia":["hello"]},
 "directions":"Cast Nia and Bo\nNia: Hello! नमस्ते!\nBo: নমস্কার!"}
```

Place `hello.wav` in your assets folder. Use 48 kHz PCM16 WAV clips
lasting 40 ms to 12 seconds. In Cast JSON, include exactly one alias for
each line spoken by a listed actor, in order across scenes. Leave a speaker
out for silent lip animation. Unknown names and extra or missing clips fail.

```sh
aiv story examples/chime.json --assets examples --out chime.aiv
aiv story examples/chime.json --assets examples --out expanded.json
```

Expansion puts `"voice":"gift"` directly on the corresponding speech action.
You can also add it there by hand to voice just one line. In sequences with
recordings, the compiler sets scene length automatically. Each recording
gets its own duration plus 160 ms, with a minimum beat of 750 ms. Other
beats keep their usual lengths. Captions follow the recording and the
mouth closes during detected pauses. Mouth shapes are estimates based on
the caption spelling. For precise phoneme input, use scene dialogue.

Automatic dialogue and transcript captions use measured glyph advances,
wrap at a space into up to two lines, and shrink to fit. Mixed scripts
become separate editable text objects. Keep regular title layers to one
script per layer. Fonts and audio travel inside the compiled AIV.

## Automatic camera shots

Add `"camera":{"auto":"balanced"}` to a character scene. The camera
opens with the full canvas, switches to the speaker when there is time,
and can show the listener during a pause. Captions stay fixed on screen.

```json
{
  "title":"Two voices",
  "scenes":[{
    "duration":6,"background":"#FFE3AE",
    "camera":{"auto":"balanced"},
    "ensemble":{"cast":["Pia","Kit"],"action":"talk"},
    "dialogue":[
      {"speaker":"Pia","text":"Did you see that?","at":1,"duration":2},
      {"speaker":"Kit","text":"A shooting star!","duration":2}
    ]
  }]
}
```

| Pace | Minimum shot length |
| --- | --- |
| `calm` | 1.4 seconds |
| `balanced` | 0.9 seconds |
| `brisk` | 0.5 seconds |

The planner uses resolved dialogue times, including recorded voice
durations. Rapid exchanges can stay wide. With two actors, leave a
pause at least as long as the minimum shot for a listener reaction.
The compiler uses explicit expressions (`surprised`, `sad`, `angry`,
`laugh` and `curious`) for tighter framing. It does not infer emotions
from the words. A pass or handshake in an ensemble or sequence cues
a detail shot. When cues compete, hand contact takes priority over
faces, and reactions take priority over ordinary speaker shots.

Use 1–16 individual, unparented character layers that span the whole
scene, with constant scale, no root rotation and normal parallax.
The planner samples moving subjects and keeps the crop inside the
canvas. It allows up to 32 shots and 128 camera keys per scene.
Each cut uses a one-millisecond transition between ordinary camera
keys. Omit other camera fields and `lens`. Use manual keys for exact
framing or timing. See [Glow](../examples/glow.json) for a complete scene.

## Connect actions across scenes

Use a scene `sequence` to direct two to six people over several beats.
The following example sends a ball to Leo, lets him react, then
returns it to Ana in the next shot.

```json
{
  "title":"Your turn",
  "scenes":[
    {"duration":4,"background":"#B0DFDA",
     "layers":[{"kind":"circle","id":"ball","radius":28,"color":"#EA7056"}],
     "sequence":{"cast":["Ana","Leo"],"object":"ball","actions":["meet","pass","react"]}},
    {"duration":3,"background":"#B0DFDA",
     "sequence":{"continue":true,"actions":["pass","part"]}}
  ]
}
```

The compiler creates the character layers. It uses matching human
definitions if supplied. Use one to eight actions per scene. Each gets
an equal share of the duration when all actions are strings and needs at least 0.75 seconds.

| Action | Result |
| --- | --- |
| `meet` | Start apart and approach, or close the distance after parting. |
| `talk` | The actors take turns gesturing. Add scene dialogue separately for words. |
| `pass` | Approach if necessary and transfer the object to the other person. |
| `react` | The holder looks surprised and the partner responds with a wink. Without an object the first actor leads. |
| `handshake` | Approach and shake hands. Omit the object for this sequence. |
| `part` | Step apart while facing one another. The holder keeps the object. |
| `wait` | Stay in place for one beat. |

Start with `meet` for a wide entrance. Other opening actions begin
face to face. Supply one small static shape, prop or image by layer ID
in `object`. Its position follows the hands. Optional `owner` names
the initial holder and defaults to the first cast member.

Use `"continue":true` only immediately after another sequence.
It inherits the cast, stage positions, costumes, floor, spacing, prop and holder. Omit those
definitions in the continuation. Set backgrounds, camera and dialogue
per shot. Use a template for recurring scenery, as in
[Relay](../examples/relay.json). Starting a fresh cast or inserting
a scene without a sequence ends the chain. Sequences control staging
and cannot share a scene with ensemble, choreography, layout or carry.

## Coordinate a cast

Give the scene one `ensemble` and at least one second. The compiler
creates the human layers and uses their names as layer IDs. Reuse
the same names across shots to keep the same costumes and faces.
You can supply your own human definitions in `characters`.

```json
{
  "title":"Nice to meet you",
  "scenes":[{"duration":3,"background":"#FFE6B4",
    "ensemble":{"cast":["Mira","Jay"],"action":"handshake"}
  }]
}
```

The first actor stands on the left. Pairs face each other and track
one another’s eye position. Choose one action per shot.

| Action | What happens |
| --- | --- |
| `talk` | The pair take turns gesturing, one per half. Add scene dialogue with matching speaker IDs for words and lip movement. |
| `handshake` | They approach, join hands, shake twice and release. |
| `hug` | They approach, extend both arms and hold a brief embrace. |
| `pass` | The first actor gives the second a named object. The hands meet at midscene. |
| `walk` | Two to six actors walk together. Set `direction` to `left` or `right` (default). |

For example, this scene passes a ball without explicit hand positions.

```json
{
  "duration":2,
  "ensemble":{"cast":["Mira","Jay"],"action":"pass","object":"ball"},
  "layers":[{"kind":"circle","id":"ball","radius":26,"color":"#E75341"}]
}
```

Use a single static shape, image or prop for the object. Its center
and movement are generated. Keep it small enough to hold. The cast
fits the canvas above the scene `floor` (default 83% of canvas height).
Avoid duplicate IDs, layout and choreography in the same shot.
Group walks preserve left-to-right order and spacing through a shared
stride. This prevents collisions within the formation. Scenery and
other layers are outside this calculation. Each scene stages its cast
anew. Use explicit layers for custom blocking or continuity between poses.

See [Together](../examples/together.json) for all five actions.

## Walk to a destination

Give a prop or rectangle an ID. Put it before the human so the actor
appears in front. Use that ID as the actor’s `goTo` value.

```json
{
  "title":"Take a seat",
  "characters":[{"id":"Rae","human":{"outfit":"hoodie"}}],
  "scenes":[{"duration":4,"background":"#AFE0DA","layers":[
    {"kind":"rect","center":[640,650],"size":[1280,140],"color":"#346679"},
    {"kind":"prop","prop":"chair","id":"seat","center":[820,525]},
    {"kind":"character","character":"Rae","center":[240,410],"goTo":"seat"}
  ]}]
}
```

A chair or bench triggers sitting. The compiler aligns the hips with the
seat slat. A door opens in six frames on the first arrival and stays open.
Other destinations stop the character 55 scaled pixels from the near edge.
Use a single static, unrotated, unparented scene target with a center and
no timing, depth projection or motion. Leave facing automatic and omit
other movement cues. Layer start and end set the actor’s available time.

The planner follows one horizontal direction. At scale 1, feet are 190
pixels below the starting center. To guide it, use these rectangle hints.

- `"surface":"ground"` gives priority to the closest marked top under
  the actor’s x coordinate. Otherwise the planner looks for a rectangle
  at least 300 pixels wide with a top within 100 pixels of the feet.
  Fallbacks are the scene floor, then the chair, bench or door base,
  then the starting feet.
- A box resting on the floor triggers a jump. Use `"surface":"obstacle"`
  to mark a prop too. Allow 60 pixels of space each side, at most 180
  pixels of width and 145 of height. These distances scale with the actor.
  When two low obstacles leave too little landing space, the route planner
  combines them into one jump if the total span including clearance fits
  within 300 scaled pixels. This applies to static obstacles on a side-view
  route. Wider clusters require a different layout.
- A repeated rectangle with `"count":4,"step":[60,-30],"size":[60,140]`
  forms four touching treads. The first top is 30 above the lower floor.
  The reverse route descends. Use `"surface":"stairs"` to require a valid
  stair pattern. Draw the upper platform at the height of the last tread.
- `"surface":"decor"` excludes trim and background shapes from detection.

This is a side-view planner. Floors extend horizontally until stairs
change their height. It does not detect gaps, moving objects or artwork
inside SVGs. Use explicit moves for those shots. Generated routes share
the movement limits below. See [Arrival](../examples/arrival.json).

## Movement sequences

Give a named human a starting center and a list of moves. Each `at` is
the arrival time in seconds from the layer start. The actor holds the
last position until the end. This example runs up to a jump, lands on
a higher surface and sits down.

```json
{
  "title":"A short climb",
  "characters":[{"id":"Rae","human":{"outfit":"hoodie"}}],
  "scenes":[{"duration":5,"layers":[
    {"kind":"character","character":"Rae","center":[180,450],"moves":[
      {"action":"run","to":[480,450],"at":1.5},
      {"action":"jump","height":115,"to":[700,400],"at":2.6},
      {"action":"stairs","steps":4,"to":[940,280],"at":4.2},
      {"action":"sit","at":5}
    ]}
  ]}]
}
```

| Action | Route |
| --- | --- |
| walk, run | Set `to` to the next standing center. Vary y for slopes. |
| jump | Optional `to` for landing, otherwise jump in place. Height in pixels above the path defaults to 90 times scale. |
| stairs | Change both x and y. Use `steps` for the number of equal treads. |
| climb | Keep x constant and change y. Arms alternate and the default view is from behind. |
| crouch, sit, stand | No destination. Use stand to rise, or start a travel move to rise automatically. |

The standing center is roughly 190 pixels above the floor at scale 1.
Set the height of each surface explicitly. The compiler uses route
coordinates for contact and does not detect scenery or generate stairs.
Feet stay planted at support samples. Intermediate frames interpolate
the joint angles. Running adds short airborne intervals.

Omit facing for automatic turns or set a fixed direction. Use one
unrotated scene root with constant scale. The sequence controls
position, gait and posture. Leave out other action, pose, turn, path,
reach, interaction and key tracks. You can still add facial expressions,
gaze and dialogue. Carry keeps the final pose without replaying the route.

Use 1–16 moves, at least 0.12 seconds apart. Travel accepts 1–20 steps,
up to 96 pixels across and 44 high per step at scale 1. The compiler
chooses a step count if omitted. Each travel segment uses four samples
per step plus four to bring the feet together. A jump uses 20 samples,
a posture change uses six, and rising before travel adds four.
Split sequences exceeding 128 samples into shots.
See [Hurdles](../examples/hurdles.json) or [Over the box](../examples/quick-moves.json).

## Character angles

Reuse a named human character for every view. In this shot Rae looks
right, turns away and then returns to the camera over the other shoulder.

```json
{
  "title":"Turnaround",
  "characters":[{"id":"Rae","human":{"hair":"waves","outfit":"sweater"}}],
  "scenes":[{"duration":4,"layers":[
    {"kind":"character","character":"Rae","facing":"front",
     "turns":[{"at":1,"facing":"right"},{"at":2,"facing":"back"},
              {"at":3,"facing":"left"},{"at":4,"facing":"front"}]}
  ]}]
}
```

- Set `facing` to `front`, `threeLeft`, `threeRight`, `left`, `right` or
  `back`. Left and right refer to the screen. The three-quarter views
  turn 45 degrees. Omit facing to start a turn sequence at the front.
- Each turn arrives at its target at the given time in seconds from the
  layer start. Times must increase and fit within the layer. Repeat the
  previous facing to hold it. The rig takes the shorter route. Give it
  a side cue to choose the route through a half turn.
- For [automatic direction](../examples/quick-turn.json) give a walking
  character `"facing":"auto"` with a walkPath or a walk action with
  center and position keys. Horizontal segments use profiles. Vertical
  segments face back going up and front going down. Diagonals use
  three-quarter views. At corners the actor turns over up to 0.24 seconds.
  Omit turns in auto mode.
- Use up to 16 manual cues and 60 angular steps per layer. Each 15-degree
  step or hold needs at least 2 ms. Budget for the 4096 expanded layer
  limit, particularly with long expression sequences and several actors.

The rig animates joint offsets continuously and switches SVG drawings
in 15-degree steps. It uses the detailed face, with one eye in profile
and the face hidden from behind. Speech, gaze and blinks stay on the
actor's clock. Use built-in expressions or face presets. Omit separate
head directions, including head cues in beats. Custom artwork such as
headwear stays a flat attachment. To retain the original front rig,
omit both facing and turns. See [Compass](../examples/compass.json).

## Facial animation

For a close-up, put `features` inside a human definition. Each appearance
of that character keeps the same iris, brow and lip colors. A shot can
direct its own gaze, blinks and reactions.

```json
{
  "title":"Recognition",
  "characters":[{"id":"Rae","human":{"features":{"iris":"#207D76","freckles":true}}}],
  "facePresets":[{"id":"aha","mood":"surprised","brows":"raised","mouth":"grin"}],
  "scenes":[{"duration":3,"layers":[
    {"kind":"character","character":"Rae","scale":2.5,"center":[640,610],
     "expression":"curious","expressions":[{"at":1.3,"name":"preset:aha"}],
     "facial":{"blinks":[0.8],"blend":0.2,"gaze":[{"at":0.6,"x":1,"y":0}]}}
  ]}]
}
```

Any of `human.features`, a `facial` object on a character or face layer,
or an expression starting with `preset:` activates the detailed face.
The original face remains the default. Use built-in expressions and
presets for detailed faces. Custom `asset:` expressions supply a complete
face and cannot be combined with these controls.

| Field | Values |
| --- | --- |
| human.features | Optional iris, brows and lips colors in #RRGGBB or illustration tokens, plus boolean freckles |
| facial.brows | relaxed, raised, knitted, worried, arched |
| facial.mouth | rest, smile, grin, frown, round, open, bite, tongue |
| facial.blend | Brow and lip crossfade in seconds, 0–1, default 0.16. Eye shapes switch together halfway through. Shortened at the next cue or end. |
| facial.gaze | Up to 128 increasing cues in local seconds. Each needs at, x and y. Both axes run from −1 to 1. Right and down are positive. |
| facial.blinks | Up to 32 closure times in local seconds. Leave more than 70 ms before the first, over 160 ms between times and at least 90 ms after the last. |

Omit blinks for a first blink at 1.86 seconds and another every 3.4
seconds, up to 32. Use an empty array to disable automatic blinking.
A blink closes both eyes and leaves the mouth unchanged. Use either
gaze cues or a `lookAt` target. Pupils start centered unless a cue sets
their initial position at zero.

Define up to 64 unique face presets with an ID, a built-in mood and
optional brows and mouth. Layer controls override preset shapes.
Speech tracks take over the mouth for the speaking layer, including
its pauses. Existing audio and phoneme timing still apply. Each mood
adds up to four image layers, so keep the expanded project within
4096 layers. See [Glance](../examples/glance.json) for two actors.

## Wardrobes and character identity

Define a character once and reuse its ID. To change clothes without
redrawing the face, use a named wardrobe. Here Mira wears her default
sweater in the first shot and a team uniform in the second.

```json
{
  "title":"Match day",
  "wardrobes":[{"id":"team","outfit":"tunic","hat":"cap","shirt":"#187C85"}],
  "characters":[{"id":"Mira","human":{"age":"child","hair":"braids","outfit":"sweater"}}],
  "scenes":[
    {"duration":2,"layers":[{"kind":"character","character":"Mira","action":"wave"}]},
    {"duration":2,"layers":[{"kind":"character","character":"Mira","wardrobe":"team","action":"nod"}]}
  ]
}
```

Give each wardrobe a unique `id` and an `outfit`. Define up to 64.
The wardrobe replaces the outfit, hat, scarf and cape together. Omitted
shirt, pants and shoe colors keep their previous values. Use `hatColor`
with a hat or let it match the shirt. Wardrobe colors accept illustration
palette tokens. Custom `headwear` cannot share a head with a built-in hat.

- Inside `human`, a wardrobe sets the default clothes.
- On a character layer, a wardrobe overrides those clothes for that instance.
- In a screenplay, `{"change":"Mira","wardrobe":"team"}` keeps the new look
  in later shots. Supply either wardrobe or outfit. Optional shirt wins.

Age changes the face and head size. Children have rosy cheeks and a
1.19 head scale. Seniors have silver temples, smile lines and a 0.97
head scale. Build adjusts torso and limb widths while keeping joints
in place. Slim and broad use torso widths of 0.87 and 1.17. Explicit
`headScale` and `torsoWidth` override preset dimensions. Set layer
`scale` separately for height. See [Parade](../examples/parade.json).

## Props and streets

Ask a model to place objects by name. This example works offline with no
asset folder. The car moves across a row of buildings in three seconds.

```json
{
  "title":"Last light",
  "styles":[{"id":"plum","ink":"#392751","accent":"#F58962"}],
  "environments":[{"id":"block","landscape":"street","style":"plum","time":"night","seed":12}],
  "scenes":[{"environment":"block","duration":3,"layers":[
    {"kind":"prop","prop":"lamp","center":[380,400]},
    {"kind":"prop","prop":"car","style":"plum","center":[-130,585],
     "keys":[{"at":3,"center":[1410,585]}]}
  ]}]
}
```

| Prop | Default width × height |
| --- | --- |
| house, shop, tower | 180 × (80 + 60 per floor) |
| car, bus | 240 × 110, 320 × 140 |
| tree, pine | 160 × 260 |
| bench, table, chair | 180 × 100, 180 × 100, 80 × 110 |
| door | 200 × 400 |
| lamp, planter | 64 × 240, 96 × 90 |

Use `scale` to preserve proportions or `size` to stretch. Houses default
to two floors, shops to one and towers to five. Set `floors` from 1 to 6.
Use `lit` on buildings (default false) and lamps (default true).
Use `color` for the main paint. Other controls follow image layers,
including keys, repetition and lens depth. Omit `asset`. Each drawing is
static and identical drawings share one embedded SVG across scenes.

A prop or street can select `coastal`, `storybook`, `noir` or a custom
style. Define up to 64 unique style IDs outside those reserved names.
Override any of `ink`, `paper`, `accent`, `water`, `leaf` and `wood` with
six-digit hex colors. Missing colors use the story illustration palette
(default coastal) plus green leaf and brown wood. Street style applies
to the facades. Give foreground props the same style explicitly.
The project supports up to 256 distinct generated prop drawings.

Keep the street seed and canvas constant across cuts to preserve the
buildings. Night lights their windows. Place feet near 72% of frame
height for the sidewalk and wheels near 90% for the road. Try
[Corner shop](../examples/quick-prop.json) or [Avenue](../examples/avenue.json).

## Choreography

Ask a model for one scene with `duration` and `choreography`. This entire
project needs no media files or explicit keyframes.

```json
{"title":"Take a bow","scenes":[{"duration":4,"background":"#FFD78F","choreography":{"cast":["Mira","Jay"],"moves":["sway","celebrate","bow"],"stagger":0.18,"camera":"push"}}]}
```

- List one to six distinct character IDs in `cast`, left to right.
  The compiler makes a human for each undeclared name and keeps that
  appearance across scenes. A top-level character definition takes priority.
  Cast IDs become layer IDs, so keep them distinct from your other layers.
- Supply one to sixteen `moves` in order. Repeat a name to repeat its motion.
  Try `sway` for alternating reaches, `stretch` for a crouch and overhead
  reach, `shrug` for a puzzled glance, `celebrate` for a cheer, or `bow`
  for a presentation and nod. Each move returns to standing.
- Omit `stagger` to move in sync. Otherwise each successive performer
  starts that many seconds later. Budget at least 0.4 seconds per move plus
  the stagger times the number of followers. Three performers with two
  moves and a 0.2-second stagger need at least 1.2 seconds. All performers
  get the same amount of motion time divided equally between moves.
- Inside choreography, `camera` can be `push` for a gentle zoom or `sweep`
  for a left-to-right pan. Omit it to supply your own scene camera.
  Templates and scene layers can provide scenery behind the dancers.

For individual performances, use `leanLeft`, `leanRight`, `stretch` and
`shrug` anywhere a pose is accepted, including beats and routine steps.
Use a human definition to add glasses and a scarf in six-digit hex colors.

```json
{"id":"Jay","human":{"hair":"curls","glasses":"#232039","scarf":"#FFD569"}}
```

The glasses follow the face. The scarf has two linked sections with a delayed
swing. Set `human.badge` to an artwork ID for a 28×28 chest emblem.
See [Ripple](../examples/ripple.json) for an inline SVG badge, sunset
scenery and two camera moves. All graphics and motion compile into the
same offline AIV format.

## Media libraries

Attach a file named ride.mp4 using **AI story → Add media**. Tell the
model to use the local alias `ride`. The following project needs at least
three seconds of footage.

```json
{
  "title":"Two views",
  "media":[
    {"id":"road","video":"ride","loop":true},
    {"id":"back","video":"ride","trim":[1,3],"speed":0.5,"reverse":true}
  ],
  "scenes":[{"duration":4,"layers":[
    {"kind":"media","asset":"road","placement":"background"},
    {"kind":"media","asset":"back","placement":"top-right"}
  ]}]
}
```

- Define up to 32 media ids. Each definition takes one local `video`
  alias or an ordered list of 1–256 still aliases in `frames`. Reference
  the definition id with `asset`. Each layer starts at the beginning of
  the prepared clip. Reuse it across scenes or define another edit of
  the same local file. Use scene layers or scene templates.
- Sequence frames can be inline artwork or local PNG, JPEG or SVG files.
  Set `fps` from 1 to 60, default 12. Use equal aspect ratios and set
  layer `size` for non-square sequences. [Signal](../examples/quick-media.json)
  is a self-contained example.
- `trim` is a start and exclusive end in seconds rounded to source frame
  boundaries. Omit it for the full source. Set `reverse` to read the
  selected range backward. `speed` is a multiplier from 0.125 to 8, rounded
  to three decimal places. Playback holds the final frame unless `loop`
  is true. To stop the layer earlier, set layer `end`. Each layer can
  last up to 30 seconds. Sequence spans count toward the 4096-layer limit.
- `placement` accepts background, top-left, top-right, bottom-left or
  bottom-right. Background fills and crops to the canvas. Corner insets
  accept optional size. These placements stay fixed under camera motion.
  Omit placement to use ordinary center, size, transform keys or parenting.
  Video dimensions default to a proportional fit. Sequence defaults assume
  square frames. Use ordinary shapes or static images for mask sources.
- Attach MP4, MOV, WebM or MKV clips with standard MP4/MOV or Matroska
  headers. FFmpeg and ffprobe convert them locally during authoring.
  Use clips up to 30 seconds with source dimensions up to 4096 per side.
  AIV stores visual frames at 30 fps, up to 1280 × 720. Each converted
  or retimed clip must fit 64 MiB. Larger loops or slower clips can reach
  this limit. Studio accepts 32 MiB total attachments. Playback uses the
  embedded frames without FFmpeg or access to the original file.
- Storyboard video ignores source audio. Add an independent WAV track
  with the scene audio mixer. Changes to video timing leave WAVs unchanged.

To rebuild [There and Back](../examples/replay.json) use the included
[ride.aivmj](../examples/ride.aivmj), a silent 640 × 360 excerpt from
*Special Delivery*. This portable input needs no transcoding.

```sh
aiv story examples/replay.json --assets examples --out replay.aiv --json
```

Keep only one file per alias in the asset folder. For the example above,
replace ride.aivmj with ride.mp4 in a separate folder when using your own
footage. Use the folder path after `--assets`.

## Tween shapes

Give an AI model a sequence of silhouettes in drawing order. This
[complete example](../examples/quick-tween.json) uses no assets.

```json
{
  "title":"Wish",
  "tweens":[{"id":"wish","shapes":["star","heart","star"]}],
  "scenes":[{"duration":3,"layers":[{"kind":"vector","tween":"wish","size":[320,320],"color":"#FFB957"}]}]
}
```

Use up to 32 named `tweens`. Each takes 2–9 shapes, including `circle`,
`square`, `diamond`, `triangle`, `star`, `heart` or a single closed SVG
path such as `M50 4Q95 50 50 96Q5 50 50 4Z`. Use a 100 by 100 coordinate
system and avoid holes, arcs and self-intersections. The compiler samples
64 points around each outline, aligns winding and start points, then eases
between matching points. Fine corners can soften. Use the original
`d` and `morph` pair for exact matching Bézier commands.

Set `repeat` on the definition to 1–8. For multiple cycles repeat the first
shape at the end. Each transition receives equal time within the layer.
Allow at least one frame per transition plus one for the final shape.
A layer uses up to 96 SVG samples and can have a stroke or reflection.
Use `tween` in place of `d`, `morph` and `draw`.

In [Gust](../examples/gust.json) two layers share one sequence while Aya
reacts with `sleepy`, `curious` and `laugh`. Set `hair` to `ponytail` or
add a `cape` color inside `human`. Each has two linked sections attached
to the head or torso. Local `wind` controls the swing from 0 (still) to
1 (strong), default 0.65. It is independent of scene physics.

## Animate one drawing

Ask a model to draw an SVG with one named group per moving part. This
[self-contained example](../examples/quick-puppet.json) needs no local files.

```json
{
  "title":"Little fish",
  "rigs":[{"id":"fish","svg":"<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 160 90'><g id='tail'><path fill='#FF754E' d='M5 8L55 45L5 82Z'/></g><g id='body'><ellipse cx='94' cy='45' rx='60' ry='34' fill='#FFC459'/><circle cx='128' cy='37' r='6'/></g></svg>","joints":{"tail":{"at":[48,45]}}}],
  "scenes":[{"duration":3,"layers":[{"kind":"rig","rig":"fish","scale":3}]}]
}
```

Use a natural-size `viewBox='0 0 W H'` and 1–32 top-level `g` elements
with unique IDs in drawing order. Put opacity on the groups. Nested paths
and groups move together. Keep the canvas tight because each part retains
the original viewport. Use the same safe shapes and palette tokens as
inline artwork. Ungrouped shapes and scripts are rejected.

The compiler estimates pivots from each group's bounds and uses the motion
names below. A group named `body` automatically parents the others. Without
it, groups attach to the rig root. For a chain, set a joint's `parent` to
another group ID. Give `at` in absolute SVG coordinates to pin an exact hinge.
A child follows its parent's rotation. Avoid parent cycles.

For a reusable loop, add `"motions":[{"id":"swim","angles":[0,-16,0,16,0]}]`
at the top level. On any joint or individual part use `"clip":"swim"` in
place of `motion`. Each of up to 64 clips takes 2–9 equally spaced angles
in degrees from −360 to 360. End on the starting angle. Set `cycles` on
each rig instance to repeat the loop 1–16 times.

For a flexible object, use `{"id":"kelp","image":"frond","bend":0.21}` in
`rigs`. Supply `frond` through `art` or a local still image alias. The top
and side edges stay fixed. Leave space at the sides, and rotate the layer
180 degrees to anchor a plant at the bottom. Bend defaults to 0.16 and
must be positive and at most 0.3. The compiler uses a 4 by 8 grid split
into triangles and bakes eight transparent PNG frames per loop. Each
input can contain up to 1,048,576 pixels, with 2,097,152 total across
image rigs. Use `scale` to enlarge a small drawing. Keep the original
JSON to revise the mesh or clips after compiling.

See [Lagoon](../examples/lagoon.json) for both techniques in one scene.
Each definition uses exactly one of `parts`, `svg` or `image`.

## Reusable rigs

Add a `rig` layer to a scene or template. Move the root using center keys
or a path. Scale the whole rig with `scale`. Each part becomes a normal,
editable image layer. A rig instance called `scout` has children with
names such as `scout__tail`. The compiled project includes their artwork.

```json
{"title":"Scout","scenes":[{"duration":3,"background":"#FFE5B4","layers":[{"kind":"rig","rig":"dog","center":[250,400],"cycles":5,"keys":[{"at":3,"center":[1030,400],"ease":"linear"}]}]}]}
```

| Built-in | Parts you can replace | Motion |
| --- | --- | --- |
| cat, dog | tail, farRearLeg, farFrontLeg, body, rearLeg, frontLeg, head | Head nods, tail wags and legs alternate during travel |
| van | body, rearWheel, frontWheel | Wheels follow horizontal travel and easing, including stops and reverse |
| windmill | tower, rotor | Rotor spins about its hub |

Define up to 64 rigs in the top-level `rigs` list. Each needs a unique ID
and 1–32 part entries. A `base` names one of the four built-ins.
An entry matching a built-in part replaces the art and inherits its
geometry unless overridden. New parts need a size. This example adds a
bag to a van using the art ID from [Ramble](../examples/ramble.json).

```json
{"id":"tourer","base":"van","parts":[
  {"id":"bag","asset":"rambleBag","parent":"body","center":[-45,-98],"size":[130,46]}
]}
```

Omit `base` for a custom character. The following definition uses two
art IDs from the same example. Instantiate it with
`{"kind":"rig","rig":"finch","cycles":7}`. Reuse the definition across
scenes without repeating SVG markup.

```json
{"id":"finch","parts":[
  {"id":"body","asset":"finchBody","size":[100,50]},
  {"id":"wing","asset":"finchWing","parent":"body","center":[6,3],
   "size":[60,40],"pivot":[24,11]}
]}
```

Use existing image assets or inline SVG art. Write parts in drawing order
from back to front. Parent references are local to the rig. A part's
`center` places its joint relative to the parent joint, defaulting to
[0,0]. Its `pivot` is the offset of that joint from the center of the
image in rendered rig units. Positive y points down. A child inherits
the parent's movement. Cycles in the parent graph are invalid.

| Exact part ID | Default motion |
| --- | --- |
| head | nod |
| tail | wag |
| wing, leftWing, rightWing | flap |
| rotor, propeller | spin |
| wheel, frontWheel, rearWheel | roll |
| leftLeg, frontLeg, farRearLeg | step |
| rightLeg, rearLeg, farFrontLeg | opposite |
| Other names | still |

Set `motion` on a part to override the inferred behavior. Use `still`
for a fixed part. The compiler estimates pivots for named joints. It
does not segment a single drawing or infer anatomy from pixels.

- `cycles` sets 1–16 repetitions over the visible span. Allow at least
  eight milliseconds per cycle for oscillating parts. Defaults use the
  span or horizontal travel for walking rigs. Idle animals stay planted
  unless cycles are explicit.
- Use linear horizontal keys for the most convincing strides. The gait
  lifts each paw during recovery and caps reach to the leg length.
  Curved paths, variable speed or very long steps may show sliding.
- Rolling uses the wheel height as its diameter and requires constant
  instance scale. Rotation follows horizontal position keys independently
  of cycles. Vertical travel alone does not rotate the wheels.
- Definitions share the project’s ordinary layer, key and asset budgets.
  Use a custom character instead for dialogue, hand targets or lip sync.

## Illustration palettes

Use one top-level `illustration` setting to coordinate backgrounds, costume
details and inline SVG artwork. [The beacon](../examples/beacon.json)
demonstrates all three. Here is a complete minimal story.

```json
{"title":"Sailor","illustration":"coastal","characters":[{"id":"Sol","human":{"hair":"quiff","outfit":"sailor","shirt":"{{accent}}"}}],"directions":"In the harbor at sunset, Sol waves."}
```

| Palette | `{{ink}}` | `{{paper}}` | `{{accent}}` | `{{water}}` |
| --- | --- | --- | --- | --- |
| coastal | #113956 | #FFF3D4 | #FC6948 | #319CBA |
| storybook | #46305E | #FFF1BC | #F48564 | #618E82 |
| noir | #141B30 | #EEE8D5 | #DA424B | #647D97 |

Use these tokens in inline SVG fill and stroke values or in a human
character's shirt, pants, shoes, hairColor, scarf or glasses. Keep skin
as a literal hex color. Literal colors stay fixed. Templates for text use
their own scene values. External images and PNGs keep their original colors.

The compiler resolves tokens before checking SVG safety. It gives each
recolored SVG a content-based asset name so several palettes can coexist in
Studio history. Use the original art ID in JSON. The expanded storyboard
retains the palette and tokens for later edits. Only ordinary SVG and
animation tracks are needed for offline playback.

For a custom hat, give a character `"headwear":"cap"` inside `human`.
Add this item to the project's `art` array.

```json
{"id":"cap","svg":"<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 180 90'><path fill='{{accent}}' d='M20 60Q90 -40 160 60Z'/><rect fill='{{ink}}' x='15' y='58' width='150' height='12'/></svg>"}
```

The headwear image spans 180 × 90 rig units with its center 129 units above
the head joint. Leave space above the actor when framing large hats.
`headScale` scales the whole head, face and attached art about the neck.
`torsoWidth` changes the shirt silhouette and badge placement. The limb
anchors and walk length stay fixed.

For an illustrated setting try `Scene harbor at sunset` or a named
environment with `"landscape":"harbor"`. The shoreline, water and pier
move at different parallax rates. Use the same seed to keep houses and
wave positions consistent across cuts. Night adds lit windows, a lighthouse
beam and reflected light. The beam and ripples are drawn into the scenery.

## Story mode

Use a single `directions` string beginning with **In**. A model can return
this complete storyboard. Escape dialogue quotes inside JSON.

```json
{"title":"Good news","directions":"In the forest at sunset, Mira waves and Jay waits. Mira says \"We did it!\" Jay gasps. Both cheer."}
```

The offline parser supports the following controlled English.

- Start a location with `In the forest,`, `In the mountains,`, `In the harbor,`,
  `In the city,`, `In the library,`, `In the cafe,`, `In the classroom,` or
  `In the lounge,`. Optionally add `at day`, `at sunset` or `at night`
  before the comma. Include the opening action after the comma.
- Use a period or newline between shots. An optional `Then` can start
  the next sentence. Join simultaneous actions with lower-case ` and `.
  Use one action per actor. Each sentence can have up to 512 bytes.
- Use one to four distinct actor IDs per location. Keep spelling and case
  consistent. Existing top-level character definitions override generated
  looks. Names appear on screen in order of introduction from left to right.
  New arrivals have reserved space. Actors stay present at their last
  positions until another location starts. Their appearance carries over.
- Write `Mira waits`, `waves`, `walks left`, `walks right`, `smiles`,
  `frowns`, `shrugs`, `gasps`, `nods`, `bows` or `cheers`. A walk ends
  at the edge of an actor's lane. Reverse direction before walking again.
  For two established actors use `Both cheer`. For two or more use
  `They wave`. Use the plural verb form for group actions.
- Give speech its own sentence, for example `Mira says "Look! A light."`
  The closing quote ends the shot. Use straight double quotes and 1–80
  characters on one line. Quoted words and punctuation are preserved.
  The compiler creates silent lip animation and captions. To add a voice,
  expand the scenes, supply a WAV alias on the dialogue line, remove the
  line duration and allow enough time in the scene for the recording.
- Each location opens wide. Following shots use closer framing for
  speakers and reactions, track individual walkers or hold the group in
  view. The compiler cuts within locations and dissolves between locations.
  Use up to 100 shots within the ordinary project budgets. Keep recipes
  and line-based Scene commands in separate projects from story mode.

Run `aiv story examples/signal.json --out shots.json --json` to see the
shot list and timings in the CLI report. Edit the generated JSON to
override camera keys, gestures and duration. Then run
`aiv story shots.json --out movie.aiv --json`. See [The last signal](../examples/signal.json)
and its [expanded scenes](../examples/output/signal.json).

## Short scene directions

Give the model the [short prompt](directions-prompt.txt) and your brief.
Choose one of `directions`, `screenplay` or `scenes`. Directions use a small
English vocabulary parsed locally. No network or model call is required.

```json
{
  "title":"Welcome",
  "recipes":{"greet":"Mira waves\nZoom in"},
  "directions":"Scene forest at sunset\nTitle Welcome home\nUse greet\nScene city at night for 3s\nUse greet"
}
```

Start with a Scene line. Each Scene creates a new shot. Blank lines are
ignored. Use one instruction per line. Keywords ignore case. Names and
recipe ids are case sensitive. The subjects act simultaneously in order
from left to right. Start a new shot for sequential actions.

| Example | Choices |
| --- | --- |
| Scene forest at sunset for 3s | forest, mountains, harbor, city, library, cafe, classroom or lounge. Optional time day, sunset or night. Optional duration 1–30 seconds. |
| Title Welcome home | One title and one Subtitle, each 1–48 characters |
| Weather snow | snow, rain or clear |
| Zoom in | in or out |
| Mira walks right | walks left, walks right, waves, nods, bows or cheers |
| Show gold star | gold, red, blue, mint or white with star, triangle, diamond or hexagon |
| Use greet | Insert a named recipe containing subject, text, weather or camera instructions |

Use single-word actor names starting with an ASCII letter. Avoid command
names. An existing character id selects that design. Otherwise a human
is generated once per actor. Subjects share up to four lanes per shot.
Walking takes at least 3.6 seconds by default. Other shots take at least
2.5 seconds. More title text adds reading time. An explicit duration
overrides those defaults. Shots after the first start with a short dissolve.

Keep within 100 scenes, 32 recipes and 512 expanded instructions, plus the
usual storyboard limits. Recipes cannot nest or start a scene. Keep lines
under 513 bytes and recipe bodies under 4097 bytes.

The compiler repairs an unambiguous one-character keyword error, including
adjacent transpositions, for words of at least three ASCII characters in
supported positions. For example, `Scene forset` selects forest. Check the
correction list before applying. Names, labels and recipe references are
never spellchecked. Invalid instructions produce line or recipe diagnostics.

```sh
aiv story examples/journey.json --json
aiv story examples/journey.json --out expanded.json
aiv story expanded.json --out journey.aiv
```

The first command validates without writing a file. The second saves
[ordinary scenes](../examples/output/journey.json) for detailed editing.
Corrections appear on stderr or in the JSON validation result. Keep the
[compact original](../examples/journey.json) to edit the reusable recipe.

## Cinematic shots

Start with [a short orbit](../examples/quick-cinema.json) or open
[Vigil](../examples/vigil.json) for a focus pull across a lake.
Place this lens object inside a scene.

```json
{"preset":"orbit","orbit":18,"focus":0,"focusTo":0.82,"aperture":19,"shutter":0.85,"rays":0.38,"fog":0.22}
```

| Preset | Motion | Lighting |
| --- | --- | --- |
| reveal | Travel forward 0.18 depth units | golden |
| drift | Move right 9% of the canvas width | moonlight |
| orbit | Sweep 24 degrees horizontally | studio |

A nonzero travel vector or angle overrides the corresponding preset
motion. Choose a lighting preset separately to change the light.
Use `orbit` within ±45 degrees. The initial focus depth is the orbit
pivot. The camera rotates the depth planes around this point while
artwork faces the viewer. Leave extra room at the edges.

- Set `focusTo` and a positive `aperture` for a focus pull. The first
  and final 18% of the shot hold their focus. Between them, focus
  changes smoothly. Use projected image layers at two distinct z values.
- `shutter` from 0 to 1 controls directional motion blur. Nine samples
  cover up to one frame of projected center motion, capped at 20 source
  pixels on either side. This approximates translation, excluding spin,
  parent motion and changes in the outline.
- Set `mirror` on a projected image from 0 to 1 for a vertically flipped
  copy fading below its bottom edge. The reflection follows the image.
  It does not detect nearby surfaces or reflect other objects.
- Animated focus, shutter and reflections require simple inline SVG or
  PNG images. Omit delay, mask, clip, blend and static shadow. The compiler
  uses up to 32 timed samples per layer, merging consecutive duplicates.
  Start with small images to fit the lens pixel budget.
- `rays` and `fog` from 0 to 1 control drifting translucent overlays.
  These simulate light shafts and mist without geometry-based scattering.
  Place titles above depth 85 to keep them clear.

## Perspective and focus

Use a scene `lens` with ordinary flat layers. This [minimal example](../examples/quick-lens.json)
needs no artwork.

```json
{
  "title":"Depth",
  "scenes":[{"duration":3,"lens":{"travel":[100,0,0.2],"lighting":"studio"},"layers":[
    {"kind":"circle","center":[860,360],"radius":240,"color":"#67D4EB","z":1},
    {"kind":"star","center":[590,360],"size":[160,160],"color":"#FFBA44","z":0}
  ]}]
}
```

- Give a root layer a `z` from −0.75 to 10. The camera looks past the
  canvas center. A layer at 0 starts at normal size, 1 at half size
  and −0.5 at double size. Higher integer `depth` still draws later.
  Within a depth, farther planes draw first. Unprojected layers sort
  alongside z zero. Put overlays at a high depth.
- Set `travel` to [right, down, forward] for an eased camera move over
  the scene. The first two values are pixels within ±8192. Forward is
  within ±4. With no orbit the projection scale is
  `1 / (1 + z - forward)`. Keep the denominator at least 0.2.
  Each of up to 64 planes uses at most 48 position and scale keys.
  This is a 2.5D camera with parallel planes and no 3D geometry.
- A lens replaces `camera`. Avoid `fixed`, `parent` or `parallax` on a
  projected root. Its children inherit the projection. Built-in forest,
  city, street, mountain and harbor scenery automatically separates into planes.
  The sky stays fixed. Leave extra artwork at the edges during large moves.
- Set `focus` to a z value and `aperture` from 0 (sharp) to 32.
  For inline SVG or PNG image layers the compiler uses the difference in
  initial projection scale to bake a blur of up to 48 source pixels.
  Focus stays fixed unless you set `focusTo`. Other layer types stay sharp.
- Use `cast:true` on a projected inline image to animate a soft silhouette
  behind it. This follows its parent and shifts with the lighting preset.
  It is a drop shadow without surface or occlusion calculations.
  Omit shadow, mask, clip and delay on that layer. Padded images use a
  4,194,304 pixel limit each and 16,777,216 total before deduplication.
- Choose `golden`, `moonlight` or `studio` for a moving light and default
  grade. An explicit grade takes precedence. The [Ascent storyboard](../examples/ascent.json)
  reuses one balloon SVG across three distances. Keep the JSON to change
  the lens settings after compiling.

## Direct a conversation

The [two-line example](../examples/quick-director.json) needs no artwork or audio.

```json
{
  "title":"Secret",
  "screenplay":{"style":"comedy","lines":["Mira: Did you tell anyone?","Jo: Only the whole town!"]}
}
```

Add `style` inside a structured screenplay. These presets apply across
the script, including lines expanded from named sequences. By default the
first line opens wide. Later dialogue with a listener uses the following rules.

| Style | Automatic choices |
| --- | --- |
| drama | Close for fear or sorrow, shift for surprise or wonder, otherwise reverse |
| comedy | Shift for joy or surprise, otherwise keep both actors in frame |
| intimate | Shift for wonder or sorrow, otherwise close |

A question mark suggests wonder. A trailing ellipsis suggests sorrow.
An exclamation mark suggests surprise in drama and joy otherwise.
Other lines default to calm. These are punctuation rules. For precise
direction, write a structured cue like this one from [The last ferry](../examples/ferry.json).

```json
{"speaker":"Sol","text":"I rented the lighthouse.","emotion":"joy","reaction":"surprise","duration":2.3}
```

- Use `emotion` for the speaker and `reaction` for the listener. Both accept
  calm, joy, fear, anger, sorrow, wonder or surprise. The compiler times
  face changes and body poses to each line. Choose either `emotion` or
  `expression`. Speech mouth shapes take precedence while talking.
- A reaction selects a shift even on the first line. For a wider view,
  set `shot` to `pair` or `wide`. Use `to` to pick another onstage actor. Include silent listeners in `cast`.
  A shift holds the two-shot for 28% of the shot, pans and zooms onto
  the listener by 78%, then holds. Dialogue continues under the move.
  This changes framing without simulating optical blur.
- Actors keep their marks and facing across cuts. The last directed
  expression carries into the next listening shot until a new cue.
  A solo speaker gets a close-up after the opening. Use `style` for
  the whole conversation or opt in for one line with `emotion`,
  `reaction` or `shot` set to `shift`. Single lines default to drama.
  Existing scripts without these controls retain the original rules.

## Screenplays

For dialogue, give the model [this short example](../examples/quick-script.json).
Use `screenplay` alone for dialogue. Studio also accepts the following
plain text via **AI story → Video brief → Use script**.

```text
ENTER Mira
Remy: Did you see it?
Mira: A shooting star!
EXIT Mira
```

Each nonblank line becomes one shot. Actors stand left to right in order of
first appearance. An actor starts onstage unless their first cue is ENTER.
Use simple names beginning with an ASCII letter, followed by letters, digits,
underscores or hyphens (64 characters total). The compiler draws a human for
each name. A matching top-level character definition overrides the default.

For more control, mix short dialogue with structured cues.

```json
{
  "title":"One wish",
  "screenplay":{
    "cast":["Mira","Remy","Sky"],
    "lines":[
      "Mira: Did you see it?",
      {"speaker":"Remy","to":"Mira","text":"A shooting star!"},
      {"focus":"Sky","expression":"surprised","duration":1.2},
      {"speaker":"Sky","text":"Make a wish.","to":"Remy","shot":"pair"},
      {"use":"leave"}
    ],
    "sequences":[{"id":"leave","lines":["EXIT Mira",{"exit":"Sky","side":"right"}]}]
  }
}
```

- An explicit cast fixes the left-to-right order. Keep 1–6 actors. Use
  `environment` on the screenplay to repeat a named location across cuts.
- Automatic framing opens wide, cuts to a reverse angle for replies to the
  previous speaker, and otherwise pushes in on the speaker. The listener
  defaults to the previous speaker or the nearest other actor still onstage.
  Override with `to`. Choose `shot` from auto, wide, close, pair, shift or reverse.
  Pair shows two actors. Reverse uses a stylized foreground silhouette on
  the listener's side. Both require a listener.
- Keep each line under 181 characters. Speech duration follows text length
  unless you set `duration` (0.04–12 seconds) or `voice` (a local 48 kHz
  PCM16 WAV alias up to 12 seconds). Allow 0.1 seconds before speech and
  0.2 after. Text alone animates mouths silently. Optional `phonemes` guides
  articulation. Set `captions` to false on the screenplay to hide captions.
- Use `expression` on speech or focus. Entrance and exit cues take optional
  `side` left or right. Movement and reaction durations range from 0.2 to
  12.3 seconds. Actors must be onstage to speak, react, listen or exit.
- Define up to 32 named sequences. Each use expands in place. No nesting.
  Keep within 100 expanded shots and the usual project limits. Save the
  JSON separately to revise the script after applying it.

To build [The Last Star](../examples/reunion.json) with its two local WAVs,
run `aiv story examples/reunion.json --assets examples --out star.aiv`.
The compiled project embeds both recordings.

## Screenplay actions

Use structured cues in `screenplay.lines` or in a named sequence.
[Pass it on](../examples/quick-action.json) needs no local media.

```json
{
  "title":"Pass it on",
  "screenplay":{"lines":[
    {"pick":"Ava","prop":"star"},
    {"give":"Ava","prop":"star","to":"Bo"},
    "Bo: Thank you!"
  ]}
}
```

Each action creates one shot. Add `duration` in seconds from 0.2 to 12.
Add an explicit cast to control left-to-right order. Otherwise the compiler
infers the cast, including recipients. Actors must be onstage.

| Cue | Result | Default seconds |
| --- | --- | --- |
| `{"change":"Ava","outfit":"jacket","shirt":"#1497A1"}` | Cut to a human in a new outfit. Choose tee, jacket, hoodie, sailor, overalls, sweater, tunic or blazer. Optional shirt color persists with the outfit. | 1.2 |
| `{"drive":"Ava","vehicle":"truck"}` | Show an empty-handed driver crossing left to right in a car or truck. | 3 |
| `{"pick":"Ava","prop":"parcel"}` | Introduce a prop on the actor's stand or pick it up again there. | 1.4 |
| `{"give":"Ava","prop":"parcel","to":"Bo"}` | Stage the actors within reach. Both wrists meet the object halfway through the shot. | 2 |
| `{"place":"Bo","prop":"parcel"}` | Set the held object on Bo's stand. | 1.4 |

Use `star`, `ball`, `parcel` or an id from top-level `art` (up to 59
characters). Custom artwork fits a square. Each name identifies one prop.
Each actor can hold one prop and has one stand. A stand must be empty
before introducing a new prop or placing one. Only its actor can pick up
a placed item. Use a handoff to transfer ownership. Exiting with a prop
keeps it with the actor until re-entry.

Action shots use dedicated framing. Hands are chosen for the shot, so an
object may switch hands across a cut. Driving is a side-view insert and
keeps cast positions unchanged in subsequent dialogue. For custom routes
and explicit hand choices use individual scenes and interactions.

[Special Delivery](../examples/delivery.json) combines all five actions.
Run `aiv story examples/delivery.json --out delivery.aiv` to compile it.

## Vector animation

Ask for [a vector layer](../examples/quick-vector.json) to draw a shape
without a separate artwork file. Use a 100 by 100 coordinate space. The
top left is 0,0. The layer's size stretches this space to fit its box.

```json
{
  "title":"Fold",
  "scenes":[{"duration":2,"layers":[
    {"kind":"vector","size":[360,360],"color":"#FFB96A",
     "d":"M50 5 L95 50 L50 95 L5 50 Z",
     "morph":"M50 32 L95 5 L50 95 L5 5 Z"}
  ]}]
}
```

- Use SVG path data in `d`. Start with M. Use L for a line, Q or C for a
  Bézier curve and Z to close. Relative commands, H, V, S and T are also
  accepted. Keep each path within 4096 bytes and 96 normalized commands.
  Coordinates must stay within ±1000. Arcs are unsupported.
- To morph, repeat the same command sequence and point order in `morph`.
  The coordinates interpolate over the layer span. For an outline set
  `stroke` to a width from 0.01 to 100 in path units.
- To reveal a line progressively, use `draw` instead of stroke or morph.
  For example, `{"kind":"vector","size":[400,160],"d":"M5 85 Q50 5 95 85","draw":2}`.
  Each drawing segment gets equal time. The first frame is blank.
- Add `"reflection":0.35` to mirror the vector below its bottom edge at
  35% opacity. Leave an extra layer height free. The reflection follows
  the layer's movement and shape in local coordinates.
- Give a static vector without a reflection an id and use that id as
  another layer's `mask`. The mask can move using transform keys.
  Animated vectors can receive a mask and canvas `clip`. Their generated
  group cannot itself be a mask source.
- Each draw or morph produces up to 96 timed SVG frames sampled over its
  span. Short shots keep motion smooth. Repeated identical artwork is
  stored once. Stay within the project limit of 4096 expanded layers.

### Textures and atmosphere

For a textured surface try `{"kind":"texture","material":"wood","size":[500,190],"color":"#B96839"}`.
Other materials are water, linen and metal. Animate the layer position for
a drifting pattern, and use a mask to cut it to a silhouette.

Define up to 32 named looks. Select one with `"look":"dusk"` in a scene
or structured screenplay. A look can supply a background, a grade and
an atmosphere. Existing scene values take priority, including the entire
grade. Use `"atmosphere":"clear"` to suppress atmospheric light.

```json
{
  "title":"Afterglow",
  "looks":[{"id":"dusk","background":"#131630","atmosphere":"mist",
            "grade":{"filter":"teal","vignette":0.3}}],
  "screenplay":{"look":"dusk","lines":["Ava: Still here?","Bo: Always."]}
}
```

Mist, dust and aurora use animated light layers fixed to the screen.
See [Stillwater](../examples/tarn.json) for a complete example with
a moving mask, color grading and reflected mountains.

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
Choose happy, neutral, blink, wink, curious, laugh, sleepy, surprised, sad, angry or talk. Schedule
the next expression to reopen the eyes after a blink. Talk is an open mouth
pose without automatic lip sync. Use `"kind":"face"` alone on a custom head
or name an artwork entry with `"expression":"asset:smile"` (160 × 80).

## Animate a scene with effects

Choose **AI story → Effects demo** to preview [Lantern Drift](../examples/lanterns.json).
For a smaller example, paste [Starlight](../examples/quick-effects.json) into
Studio. Both examples are self-contained and need no attached media.

```json
{
  "title":"Starlight",
  "presets":[{"id":"twirl","keys":[{"at":1,"rotation":144}]}],
  "scenes":[
    {"duration":3,"camera":{"keys":[{"at":3,"center":[740,360]}]},"layers":[
      {"kind":"particles","effect":"fireflies","amount":32,"seed":7,"parallax":0.25},
      {"kind":"light","size":[700,600],"color":"#4878FF","opacity":0.4,"depth":-1},
      {"kind":"star","size":[170,170],"color":"#FFD86A","shadow":true,
       "path":[[210,440],[640,210],[1110,440]],"preset":"twirl"}
    ]},
    {"duration":2,"transition":"iris","transitionDuration":0.6,"layers":[
      {"kind":"particles","effect":"confetti","amount":64},
      {"kind":"text","text":"Make a wish","font":86,"preset":"pop","shadow":true}
    ]}
  ]
}
```

### Transitions

Omit transition for a cut. Starting with scene two, use dissolve, wipe,
slide, blinds, iris or fade. The incoming scene plays while the outgoing
image freezes. Slide pushes from the right, iris opens from the center,
blinds reveal eight horizontal strips and fade passes through black.
Set `transitionDuration` in seconds, up to the incoming scene duration.
Transitions leave audio and total runtime unchanged.

### Motion paths and animation presets

Give a layer a `path` of 2–17 [x,y] points in its parent space. Two points
give straight travel. More points give a Catmull–Rom curve through the
waypoints. Each segment gets equal time. Place points closer together
to move slowly. The curve can overshoot corners. Omit center, center keys,
walkPath and copy delay. Use `walkPath` for a character gait.

Set `preset` to pop, float, pulse, shake or spin. To share your own motion,
define up to 64 named entries in the top-level `presets` array. Each takes
1–64 keys with increasing `at` values from 0 to 1. A key at 0 sets the opening
pose. A key at 1 reaches the end of each instance, regardless of duration.
Values are relative to the original layer. Center adds pixels, rotation adds
degrees, scale and opacity multiply. A preset can animate a component as a
unit. Use each property in just one of path, preset or ordinary keys.
Keep the expanded result within 128 keys per layer.

### Depth, light and shadow

Use integer `depth` to sort siblings from back to front. Default is 0.
Equal values keep their original order. A component's internal order stays
local to the component. To vary camera pan, set `parallax` on world roots
between 0 and 4. A distant ridge at 0.25 travels a quarter of the camera
displacement. Near trees at 1.5 travel faster. Zoom and rotation are shared.
Use `fixed` for screen overlays. Extend backgrounds beyond the frame.

A `light` layer adds its color to already drawn pixels, strongest at its
center. Size gives the full width and height of the glow. Try warm orange
at opacity 0.2 over a dark sky. Animate its center, opacity or scale, or
parent it to a moving object. Add `"shadow":true` on a shape, image or text
layer for a soft silhouette. Adjust with
`"shadow":{"offset":[8,12],"blur":14,"color":"#151735","opacity":0.5}`.
Blur ranges from 0 to 64 pixels. Shadows are individually authored.
Lights do not calculate occlusion or direction for them.

### Particle layers

Use `{"kind":"particles","effect":"snow","amount":48,"seed":9}`.
Choose snow, rain, fireflies, confetti or sparks. Each emitter creates
1–128 particles (default 36) over its visible span, at least 50 ms.
Size sets the region, defaulting to the full canvas. Sparks rise from the
center. Use a color to override the palette. The optional unsigned 32-bit
seed defaults to 1. Change it to vary the pattern. Each particle becomes
an editable child. Keep the total under 4096 layers after expansion.

## Time dialogue in a scene

Open **AI story → Dialogue demo → Preview → Apply storyboard**, then press Play.
[A star for Pip](../examples/gift.json) embeds two local recordings when compiled.
The [short version](../examples/quick-dialogue.json) works with text alone.
Paste it directly into Studio or give it to a model as a starting point.

```json
{
  "title":"A gift",
  "scenes":[{
    "duration":4,
    "camera":{"follow":"speaker","offset":[0,-45],"zoom":1.15},
    "layers":[
      {"kind":"character","id":"a","center":[470,395],"head":"right"},
      {"kind":"character","id":"b","center":[810,395],"head":"left",
       "beats":[{"at":3,"pose":"cheer"}]},
      {"kind":"star","id":"gift","center":[590,365],"size":[64,64],"color":"#FFDC64"}
    ],
    "dialogue":[
      {"speaker":"a","text":"For you!","duration":2},
      {"speaker":"b","text":"Wow!","duration":2,"phonemes":"W AW"}
    ],
    "interactions":[
      {"actor":"a","hand":"right","object":"gift","at":0,"until":2,"to":[640,365]},
      {"actor":"b","hand":"left","object":"gift","at":2,"until":4,"to":[710,328]}
    ]
  }]
}
```

### Dialogue and mouth shapes

Put up to 32 lines in each scene. Use a single character layer ID as
`speaker`. Lines play consecutively. Set `at` in scene seconds to leave a
gap. Each line must fit the scene and its speaker's visible span without
overlap. Captions stay fixed on screen. Set `"captions":false` on the scene
to hide them. Keep each caption short and on one line.

Choose one timing method per line.

- Use `duration` for silent dialogue, or omit it for a reading-time estimate.
- Use `voice` with the alias of an attached 48 kHz PCM16 WAV for sound.
  The recording determines duration. Use a separate file for each line.
  Keep layer-level voice off for these speakers.

Lines last 40 ms to 12 seconds. Each line supports up to 256 phonemes.
AIV estimates English pronunciation from spelling. For control, supply
space-separated ARPAbet in `phonemes`, for example `"M UW1 V"` for “move”.
Stress digits are optional. The mouth closes for M, rounds for UW and
brings teeth to lip for V. Other shapes include open, wide, tongue, teeth
and partially open. Use SIL for a pause. The compiler distributes phonemes
across active 40 ms audio windows and closes the mouth in quiet gaps.
Timing is approximate. AIV does not transcribe or synthesize voices.
Use built-in expressions so the eyes can move independently of the mouth.

### Direction and framing

Choose an initial `head` (left, front, right) and `pose` (stand, present,
cheer, bow, crouch, sit). Add up to 64 `beats` in increasing seconds from
the layer start. Each beat sets the pose or head direction to reach at
that time. Repeat a value to hold it. Head turns move the neck and face
in 2D. Poses control the torso, head, arms, legs and feet. Use a separate
layer for walking or waving. A hand interaction takes priority over pose
motion on the participating arm.

For `camera.follow`, give a moving world-space root ID or use `speaker` for
a 400 ms eased pan when the speaker changes. The first speaker is framed
before dialogue begins. The last stays framed after dialogue ends.
`offset` shifts the framing point in world pixels. Negative Y frames higher.
Use zoom and rotation keys alongside tracking. Omit manual center values.
The camera samples up to 128 intervals, so use short scenes for fast motion.

### Pick up, carry, place and pass

Add up to 32 scene interactions in time order. Put the prop after the
actors in the layer list to paint it above their hands. Give it a center
and no timing, parent, fixed placement, repetition or keys. Choose left
or right as viewed on screen. The actor reaches for the prop at `at`,
moves it to `to` and releases at `until`. Omit `to` to carry the prop
with the actor. Chain a second actor at the release time to pass it.
Leave at least 40 ms between uses of the same hand.

Keep the actor unparented with constant scale, no rotation and no reach
cue. Place the prop 16–136 pixels from the shoulder throughout the move
at unit scale. Shoulders are 62 pixels left or right and 26 pixels above
the chest. AIV rejects out-of-range moves. Tracks are baked into editable
keyframes. Reapply the JSON after changing blocking or dialogue timing.

```sh
aiv story examples/gift.json --assets examples --out gift.aiv
aiv play gift.aiv
```

## Walk, watch, reach and speak

In **AI story**, choose **Voice demo**, preview, apply and press Play.
[Stella catches a star](../examples/stella.json) uses an original SVG suit
and a [local voice recording](../examples/stella.wav). This smaller example
uses the same recording. Omit `voice` to run it without any files.

```json
{
  "title": "Catch",
  "scenes": [{"duration": 4.5, "layers": [
    {"kind":"character", "walkPath":[[300,400],[700,400]],
     "voice":"stella", "lookAt":"star", "reach":{"right":"star"}},
    {"kind":"star", "id":"star", "center":[700,200], "size":[48,48],
     "keys":[{"at":4,"center":[810,340]}]}
  ]}]
}
```

- **Walk** uses 2–64 chest positions in pixels. The actor follows straight
  segments at constant speed for its visible span. Omit center, action and
  keys. Steps follow the distance traveled, with a maximum of 32 cycles.
  The puppet stays front-facing. Feet can slide on the ground.
- **Look and reach** accept a point like `[810,340]` or the ID of a moving
  layer. Use `left`, `right` or both inside reach. These refer to screen sides.
  Each arm bends at the elbow. The hand can reach 16–136 pixels from the
  shoulder before scaling. Outside this range the arm points at the target.
  The shoulder sits 62 pixels to either side and 26 pixels above the chest.
  Targeting uses root layer centers in the same camera space. Keep the actor
  unparented with constant scale and zero rotation. The compiler samples up
  to 128 intervals per shot. Short shots track rapid changes more closely.
- **Speak** uses the filename stem of a local 48 kHz PCM16 mono or stereo WAV.
  Choose **Add media** before copying the prompt. Files stay local.
  The clip begins when the character appears and stops at the earlier of the
  layer end or recording end, rounded down to milliseconds. Use 16 ms to 12 s
  per clip. The compiler measures speech volume about every 80 ms to animate
  jaw opening. Use clean dialogue, since background noise can move the mouth.
  This does not synthesize speech or identify phonemes.
- Put these cues on individual scene characters outside component definitions.
  Use built-in expressions with voice or lookAt. Blinks still work during speech.
  At most 256 characters can use these cues per story. Each scene supports
  32 audio clips. The resulting keys are editable. Reapply the JSON to
  recalculate tracking after changing a target or recording.

### Reuse original character art

Supply a top-level `"characters":[{"id":"Stella","parts":{"body":"suit"}}]`
and name the artwork `suit` in art or an attachment. Use
`{"kind":"character","character":"Stella"}` in any scene. Up to 128
definitions share the built-in skeleton. Replace any combination of slots.

| Slot | Artwork size | Placement |
| --- | --- | --- |
| head | 220 × 184 | Leave room for a 160 × 80 face centered at (110,105) |
| body | 130 × 126 | Center at chest |
| link | 48 × 96 | Limb pointing down from (24,18) |
| hand | 60 × 56 | Center at wrist |
| shoe | 72 × 44 | Center at foot |

Overrides like `leftArm`, `rightForearm`, `leftHand`, `rightLeg` and
`leftFoot` take precedence over shared slots. Both sides are available.
Use components with custom pivots for a different skeleton.

```sh
aiv story examples/stella.json --assets examples --out catch.aiv
aiv play catch.aiv
```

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

For a generated still, choose **Add media** and select PNG, JPEG or SVG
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
folder of images and voice clips you intend to share. Only referenced aliases are loaded.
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

The storyboard supports 2D scenes with still images and character voices. Use Studio for video, additional audio and source-level features. The language reference and an example
are in the prompt. Times round to milliseconds. Scenes are consecutive.
By default a transition lasts 500 ms or the scene length if shorter. A key time is
relative to its layer's visible start. Each property interpolates from
its own preceding key. Copies shift every center by the same multiple
of step and share an end time. IDs default to scene1, layer1, etc.
Subsequent copies append _2, _3 and so on.

Use at most 1 MiB of input, 8 MiB of expanded instructions, 1000 direct scenes,
4096 expanded layers, 128 copies and 128 keys per layer. IDs are limited
to 64 ASCII bytes and strings to 4096 UTF-8 bytes per title or text layer.
Use the bundled Latin, Bengali, Devanagari or Meetei Mayek fonts and keep
scripts in separate layers. A canvas side may reach 8192 pixels with a
16,777,216 pixel maximum area. Choose an integer frame rate from 1 to 240.

## Design reusable title cards

Ask the model to keep the layout fixed and supply a new line for each
scene. This complete [example](../examples/quick-title.json) runs for four seconds.

```json
{
  "title":"Two cards",
  "templates":[{"id":"card","layers":[
    {"kind":"text","text":"{{line}}","font":96,
     "typography":{"bold":true,"tracking":4,"reveal":"rise","seconds":0.8}}
  ]}],
  "scenes":[
    {"duration":2,"template":"card","values":{"line":"SUNRISE"},"grade":{"filter":"sunset"}},
    {"duration":2,"template":"card","values":{"line":"MOONLIGHT"},"transition":"fade","grade":{"filter":"teal"}}
  ]
}
```

A template has an id, layers and optional background and grade. Scene
layers follow template layers. A scene can replace the background or the
entire grade. Supply a string for every slot and omit unused names. Only
text fields in the template accept slots. Substitution happens once, so
values cannot introduce instructions or further substitutions. Keep the
JSON to reuse the design. The compiled file contains independently editable
scenes. Use up to 64 templates and 4096 expanded template layers.

For a working composition see [Field Atlas](../examples/atlas.json).

- Include `"typography":{}` and write `"text":"FIRST\nLIGHT"` for two lines.
  Set `align` to left, center or right within the block. Use `tracking` in
  pixels and `leading` in multiples of font size (0.5–4). Optional `bold`
  and `italic` simulate heavier and slanted type. Choose `typewriter`,
  `rise` or `wave` for `reveal`. Keep `seconds` within the layer span.
- Give a shape, text or image an id such as `window`. Add `"mask":"window"`
  to each layer it reveals. The source becomes invisible. Keep it active
  for the intended interval. Add `"clip":[100,50,400,300]` for a fixed
  rectangle measured from the canvas top left in pixels, with width and height last.
- Set `blend` to normal, multiply, screen, overlay, difference or add.
  Try screen for highlights and multiply for tinted shadows.
- Add a scene `"grade":{"filter":"vintage","vignette":0.3,"grain":0.05}`.
  Choose noir, vintage, sunset or teal, or omit the filter. Exposure accepts
  −3 to 3 stops, contrast and saturation 0–3, vignette and grain 0–1.

## Mix sound and time visuals

For a first test, paste [Three pops](../examples/quick-audio.json) into
**AI story**. This complete video needs no attachments.

```json
{
  "title":"Three pops","bpm":120,
  "audioPresets":[{"id":"soft","gain":0.4,"pan":-0.25}],
  "scenes":[{"duration":2,
    "audio":[{"sound":"pop","preset":"soft","beat":1,"count":3}],
    "layers":[
      {"kind":"circle","center":[430,360],"radius":80,"beat":1,"color":"#F28980"},
      {"kind":"circle","center":[640,360],"radius":80,"beat":2,"color":"#FFC260"},
      {"kind":"circle","center":[850,360],"radius":80,"beat":3,"color":"#45DACA"}
    ]
  }]
}
```

Ask your model to use the same beat numbers for visual entrances and
sound cues. Beat zero starts each scene. At 120 BPM, beats 1, 2 and 3
occur at 0.5, 1 and 1.5 seconds. Set top-level `bpm` from 20 to 400
(default 120). Fractional beats work. Use `beat` instead of `start` on
a scene layer or component instance, and instead of `at` on a sound.
The compiler rounds each event independently to the nearest millisecond.
For repeated sounds set `count` and optionally `every` in beats (default 1).

For narration, attach a 48 kHz mono or stereo PCM16 WAV. Tell the model
the file alias, transcript and duration. Here is a scene audio array for
a file named speech.wav.

```json
"audio": [
  {"sound":"wind","loop":true,"gain":0.3,"duck":0.75,"fade":[0.2,0.3]},
  {"asset":"speech","at":0.5,"text":"Welcome to the observatory."},
  {"sound":"whoosh","beat":4,"pan":0.6,"gain":0.3}
]
```

- Use one of `asset` (a local WAV alias without extension) or `sound`
  (click, pop, whoosh or wind). AIV generates effects offline and embeds
  each distinct sound once. To supply music, attach an authorized WAV.
- Set `offset`, `duration` and `fade` in seconds. Fades are an in/out pair.
  An omitted duration plays the remaining source up to the scene boundary.
  With `loop:true`, the remaining source repeats until the duration or
  scene ends. Explicit durations must fit. Allow 32 clips per scene,
  including repeats, character voices and spoken dialogue.
- `text` marks speech and produces editable caption layers. Longer transcripts
  split at word boundaries into roughly 35-character lines with equal time
  per line. Overlaps stack in up to nine rows. For precise timing, use
  separate cues with offsets and durations. Supply the actual transcript.
  AIV does not recognize speech. Use scene `captions:false` to hide captions.
- Set `voice:true` for speech without captions. Character voices and voiced
  dialogue already trigger ducking. A track with `duck:0.75` retains 25%
  of its level throughout any active voice interval, including speech pauses.
  Keep duck off voice tracks. Gain ranges from 0 to 4. Pan ranges from −1
  (left) to 1 (right). Reduce gain if simultaneous sounds clip.
- Define up to 64 named `audioPresets` with gain, pan, duck and fade.
  Local attributes override preset values. The compiler expands presets
  and beats into individual editable clips. Save JSON to reuse them.

[Star Radio](../examples/radio.json) uses the bundled gift.wav and thanks.wav.
From the repository root run

```sh
aiv story examples/radio.json --assets examples --out radio.aiv
aiv render radio.aiv --out mix.wav
aiv render radio.aiv --out radio.mp4
```

## Reuse a location across shots

Give the model a short direction like “Place Pip beside a star in a night
city. Cut to the same characters as the snow starts. Keep both in frame.”
This complete [example](../examples/quick-world.json) uses no attachments.

```json
{
  "title":"Homecoming",
  "environments":[{"id":"home","landscape":"city","time":"night","seed":7}],
  "scenes":[
    {"duration":3,"environment":"home","layout":"auto","layers":[
      {"id":"pip","kind":"character","action":"wave"},
      {"id":"star","kind":"star","size":[150,150],"color":"#FFD864"}
    ]},
    {"duration":2,"environment":"home","carry":["pip","star"],
     "camera":{"frame":["pip","star"]},"weather":"snow","crowd":6}
  ]
}
```

**Location.** Define up to 64 named environments. Pick `street`, `city`, `forest`, `harbor`
`mountains`, `library`, `cafe`, `classroom` or `lounge` for landscape and `day`, `sunset` or `night` for time.
Use a seed from 0 to 4294967295, default 0. Reuse the environment id
to keep the same skyline, mountains or trees. To add a landmark, set
`component` on the environment to an existing component id. Its origin
is the center of the canvas. The generated sky covers the scene background.
Reserve ids beginning with scenery, crowd and weather for generated layers.

**Weather and people.** Set `weather`, `wind` and `crowd` in the environment
or override them in a scene. Use `clear`, `rain` or `snow`. Wind runs from
−1 (left) to 1 (right), default 0.16. Set crowd to 0–32 stylized spectators.
A shared movie clock keeps their motion and precipitation in phase across
cuts. Rain and snow are screen-space effects. The crowd moves with the camera.
Use short shots under 45 seconds with these effects to stay within the
128-key track limit. Generated layers count toward the 4096-layer project
budget. Each spectator uses eight layers and precipitation uses 48.

**Placement.** Set scene `layout` to `auto`, `row` or `grid`. Omit centers
on subjects you want placed. Auto chooses columns for the canvas aspect
ratio and makes room for smaller manually positioned objects when possible.
For a predictable arrangement use row for one line or grid for roughly
square groups. Layout centers incomplete rows and scales down large subjects.
Fixed layers, parented children and motion paths retain their coordinates.
Layout uses estimated bounds for text and components. It does not check
for collisions later in the animation.

**Camera.** Give 1–16 named subjects to `camera.frame`. The camera samples
their positions, centers the combined bounds and adjusts zoom up to 3×.
The default padding is 0.12 on each side. Choose 0–0.4. Use single root
subjects at normal camera depth and omit other camera controls. Leave
extra padding for wide gestures, fast motion or oversized components.

**Continuity.** Put previous scene ids in `carry`. Each single, unmasked
root subject keeps its artwork, final position, rotation, scale, keyed
opacity, pose, head direction and expression. Refer to the carried ids
in dialogue or camera instructions. Omit duplicate declarations. Motion,
audio, fades and actions are local to a shot. Component instances reuse
their definitions and replay internal animation. Groups and particles
cannot be carried. Keep the storyboard JSON for future edits.

See [Snowline](../examples/snowline.json) for a two-character walk,
a tracking camera and a second shot with an independently directed camera.

```sh
aiv story examples/snowline.json --out snowline.aiv
aiv render snowline.aiv --out snowline.mp4
```

## Animate a physical scene

Ask the model to give each moving object a starting point and velocity.
The compiler calculates its motion. This [complete example](../examples/quick-physics.json)
needs no files or manually supplied keyframes.

```json
{
  "title":"Bounce",
  "scenes":[{"duration":3,"gravity":980,"floor":620,
    "layers":[
      {"kind":"rect","center":[640,670],"size":[1280,100],"color":"#306079"},
      {"kind":"circle","center":[180,130],"radius":52,"color":"#FFC666",
       "body":{"velocity":[310,0],"bounce":0.82}}
    ]
  }]
}
```

### Bodies and contacts

- Use scene `gravity` from 0 to 5000 pixels per second squared. Positive y
  points down. The default is 980. The canvas edges act as walls. To raise
  the bottom wall, set `floor` to its y coordinate. Draw the floor separately.
- Add `"body":{}` to drop a circle or an axis-aligned rectangle. Only
  objects with a body participate in collisions. Set `"body":{"static":true}`
  on a platform. Keep bodies inside the walls and above the floor at the start.
  Separate their initial positions. Minimum scaled diameter or side is 4 pixels.
- `velocity` is [x,y] in pixels per second with a maximum speed of 3000.
  Use a negative y velocity to throw upward. Relative mass ranges from
  0.01 to 1000 and defaults to 1. Bounce ranges from 0 to 1 and defaults
  to 0.65. Contacts use the lower of the two bounce values.
- Use single, full-scene world roots with no pivot, rotation, animation
  keys, path or preset. The solver handles translation. It omits spin,
  friction and angular momentum. Avoid very thin obstacles and extreme speeds.
- Each shot may contain 16 bodies and 32 distance constraints. Keep shots
  between 0.016 and 12 seconds. The compiler also limits total simulation
  work. Simplify dense shots if the document reaches that limit.

### A pendulum in three objects

The scene below holds the bob at its original distance from a fixed pin.
Omit the constraint color for an invisible link. An optional positive
`length` in pixels overrides the initial separation. Keep it compatible
with the shapes and walls. Two freely moving bodies can also be linked.

```json
{
  "duration": 4,
  "constraints": [{"from":"pin","to":"bob","color":"#FFEAC4"}],
  "layers": [
    {"id":"pin","kind":"circle","center":[640,130],"radius":10,"body":{"static":true}},
    {"id":"bob","kind":"circle","center":[860,300],"radius":44,"body":{}}
  ]
}
```

### Water, cloth and characters

Add scene `"water":{"level":520,"color":"#2BB4BC"}`. The level is the
y coordinate of the surface above the floor. Submerged bodies experience
upward acceleration and drag. The first 16 sufficiently fast entries
produce waves and spray. The water is a stylized surface. It does not
simulate individual fluid particles or displace a volume of water.

Set `"cloth":true` on a plain rectangle with a size and color. Its left
edge stays attached. The compiler animates 20 linked vertical strips over
a 0.016–12 second span. Try scene `"wind":0.8`. Cloth has no body contacts.
Omit masks, clipping, blend, pivot and shadow on the rectangle.

Set `"natural":true` on a character. Its torso breathes and shifts weight.
Walking adds stride-driven lift. Planted feet and hands controlled by
reach or object interactions remain independent of the torso motion.

The compiler samples motion before playback and retains up to 128 keys
per layer. Small or rapid impacts may be approximated. Save the original
JSON to change physics parameters. Carried objects keep their final
transforms. Velocity and simulation state end at each cut.

See [Tide Pool](../examples/tide.json) for a moving ball, static pier,
flag, pendulum, water and a character watching the ball.

```sh
aiv story examples/tide.json --out tide.aiv
aiv render tide.aiv --out tide.mp4
```

## Direct a human cast

A text model can generate a complete character without drawing individual
body parts. Paste this [waving character](../examples/quick-human.json)
into **AI story**.

```json
{
  "title":"Hello from Mira",
  "characters":[{"id":"Mira","human":{"hair":"bob","outfit":"hoodie","shirt":"#EA6856"}}],
  "scenes":[{"duration":3,"layers":[
    {"kind":"character","character":"Mira","gesture":"open","action":"wave","natural":true}
  ]}]
}
```

Use `"human":{}` for default styling. Each character definition uses either
`human` or the existing `parts` map. Use the definition id in the layer's
`character` field. Give each actor a separate layer id for tracking,
dialogue or carry. The same definition can appear many times.

| Field | Choices |
|---|---|
| hair | crop, bob, curls, bun, puffs, quiff, ponytail, braids, waves, buzz |
| age | child, adult (default), senior |
| build | slim, regular (default), broad |
| hat | cap, beanie, beret |
| earrings, hatColor | Six-digit hex colors or palette tokens |
| headScale | 0.8 to 1.25, default 1 |
| torsoWidth | 0.85 to 1.2, default 1 |
| headwear | Art ID for a 180 × 90 image |
| outfit | tee, jacket, hoodie, sailor, overalls, sweater, tunic, blazer |
| skin, hairColor, shirt, pants, shoes | Six-digit hex colors such as #ED8557 |
| gesture | Right hand, relaxed, open, fist, point, peace or thumbs |
| leftGesture | Left hand, same choices |

Set colors, hair and outfit inside `human`. Set hand shapes on the actor
layer. Hand shapes change the fingers. Use a pose, action or reach to
position the arm. Allow about 200 pixels above and below the actor center
at scale 1 and extra space for a wide gesture.

### Walking and expression

Give the actor a `walkPath` and `natural:true`. For example, use
`"walkPath":[[280,420],[570,420],[740,400]]` in place of a center.
The rig bends knees, raises alternating feet and rotates the shoes to
keep the soles level. The walk is stylized and front-facing. Long
strides and abrupt changes of direction can cause sliding. Keep shots
short and use another scene for pose-based acting.

Choose `"routine":"proud"`, `"shy"`, `"excited"` or `"worried"` for
a ready-made performance. Routines can also drive robot characters when
they contain no hand shapes. Voice clips, dialogue and gaze work with
the human rig. Spoken lines control the mouth during speech.

### Reusable choreography

For a custom performance add a top-level `routines` array. This example
takes a bow, then raises both arms and changes the right hand.

```json
{
  "title":"Curtain call",
  "characters":[{"id":"Mira","human":{"hair":"bun","outfit":"jacket"}}],
  "routines":[{"id":"finale","steps":[
    {"at":0,"pose":"stand","expression":"happy"},
    {"at":0.3,"pose":"bow","head":"left","gesture":"fist"},
    {"at":0.6,"pose":"cheer","head":"front","gesture":"peace"},
    {"at":0.9,"expression":"wink"}
  ]}],
  "scenes":[{"duration":4,"layers":[
    {"id":"lead","kind":"character","character":"Mira","routine":"finale"}
  ]}]
}
```

- Step times are fractions of the layer's visible duration. A step at
  0.6 lands at 2.4 seconds in a four-second performance. Use increasing
  values from zero up to, but excluding, one. Steps must remain distinct
  after rounding to milliseconds.
- Pose and head keys interpolate. Expressions and right-hand gestures
  switch at the cue. Omitted fields retain their previous state.
- Use up to 64 named routines with 1–64 steps each. Each step supplies
  at least one of pose, head, expression or gesture. Built-in names are
  reserved. Use a single scene character per layer. Omit `beats` and
  `expressions` on that layer. Pose routines require idle arms and legs,
  so omit `walkPath` and `action`.
- To stage a duet, assign the same routine to separate layers. Stagger
  their starts or vary durations for different timing. A carried character
  keeps its costume and final pose, expression and gesture. The routine
  ends at the cut.

See [Encore](../examples/encore.json) for a complete two-person performance.

```sh
aiv story examples/encore.json --out encore.aiv
aiv render encore.aiv --out encore.mp4
```
