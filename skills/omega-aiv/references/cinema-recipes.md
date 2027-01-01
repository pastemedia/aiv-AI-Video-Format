# Omega AIV Cinema Recipes & Semantic Patch Reference

## 1. High-Level Cinema Macros (Storyboard JSON)

### Scene `cinemaStyle` (replaces manual `grade`)
- `"ghibli"` — warm organic filmic contrast, gentle bloom, subtle grain
- `"klaus"` / `"cinema"` — rich theatrical vignette, warm highlight bloom, golden temperature lift
- `"moonlight"` — cool indigo moonlight palette, silver bloom
- `"golden"` — sunset/magic-hour warmth, strong golden bloom
- `"anime"` — crisp high-saturation contrast, clean halation
- `"noir"` — high-contrast desaturated monochrome with film grain

### Layer `lighting` (replaces manual `fx`; auto-enables `composite: true` on `group`, `component`, `rig`, and `character`)
- `"klaus-warm"` — warm golden rim (`-25°`), cool indigo cel shadow, dark ink silhouette outline
- `"klaus-cool"` — silver-blue moonlight rim (`-150°`), deep navy cel shadow, dark ink outline
- `"golden-rim"` — strong warm golden backlight rim + warm plum shadow
- `"moonlight"` — soft silver-blue rim + cool atmospheric tint
- `"cel-ink"` — crisp directional cel shadow + bold ink silhouette outline
- `"glow-warm"` — luminous amber/gold lantern/sun halation
- `"glow-cool"` — luminous cyan/magic halation

### Reusable Components & Per-Shot `overrides`
Define a character or prop rig once in `"components"` and direct shot-specific acting per scene:
```json
{
  "id": "ayaCloseup",
  "kind": "component",
  "component": "ayaRig",
  "center": [355, 510],
  "scale": 1.92,
  "stepFrames": 2,
  "lighting": "klaus-warm",
  "overrides": {
    "head": {"rotation": -14.0, "keys": [{"at": 1.6, "rotation": -22.0, "ease": "overshoot"}]},
    "arm": {"rotation": 62.0, "keys": [{"at": 3.5, "rotation": 56.0, "ease": "smooth"}]},
    "scarfTail": {"hidden": false, "keys": [{"at": 1.8, "rotation": 9.0, "shearX": 0.12}]}
  }
}
```
Supports overriding `hidden`, `asset` (swap mouth/eyes/prop art), `text`, `color`, `center`, `size`, `pivot`, `rotation`, `scale`/`scaleX`/`scaleY`, `shearX`/`shearY`, `blur`, `opacity`, `depth`, `blend`, `lighting`/`fx`, `stepFrames`, `keys`, and nested `overrides`.

### Scene `rackFocus`
```json
"rackFocus": {
  "from": "ayaCloseup",
  "to": "risingLanternCluster",
  "at": 1.1,
  "duration": 1.0,
  "blur": 8.0
}
```
Automatically synchronizes opposing depth-of-field blur curves (`0 -> blur` on `from`, `blur -> 0` on `to`, `ease: "ease-in-out"`) and enables `composite: true` on `group`, `component`, `rig`, and `character` targets.

## 2. Expressive Motion & Curves
- **Animation on 2s / 3s**: `"stepFrames": 2` on a character group holds character motion at 12fps inside a 24fps film while cameras, lights, and cel FX stay fluid.
- **Squash, Stretch & Smear**: animate `"scaleX"`, `"scaleY"` (`0.001..100`) and `"shearX"`, `"shearY"` (`-10..10`).
- **Curves (`keys[].ease`)**: `"smooth"`, `"linear"`, `"hold"`, `"step"`, `"ease-in"`, `"ease-out"`, `"ease-in-out"`, `"overshoot"`, `"bounce"`, `"bezier(x1,y1,x2,y2)"`.
- **Blend Modes**: `"normal"`, `"multiply"`, `"screen"`, `"overlay"`, `"add"`, `"difference"`, `"soft-light"`, `"hard-light"`, `"darken"`, `"lighten"`, `"color-dodge"`.

## 3. Movie-Wide Audio & DSP
Place continuous score/ambience in top-level `"audio"` so it spans scene cuts seamlessly; place stings/dialogue in `scenes[].audio`:
- Built-in offline sounds: `"pad"`, `"ocean"`, `"wind"`, `"chime"`, `"whoosh"`, `"pop"`, `"click"`.
- DSP mix fields: `"reverb": 0.45` (`0..1`), `"lowpass": 3800` (`80..20000`), `"highpass": 90` (`20..12000`), `"compress": 0.3` (`0..1`), `"duck": 0.45` (`0..1`), `"voice": true`.

## 4. Hash-Guarded Semantic Patch Format (`aiv patch`)
```json
{
  "version": 1,
  "base_source_sha256": "<64-hex sha256>",
  "ops": [
    {"op": "set_object", "scene": "s1", "object": "title", "property": "Color", "value": "#FFE08A"},
    {"op": "set_object", "scene": "s1", "object": "heroGroup", "property": "Fx", "value": {"blur": 2.0}},
    {"op": "remove_object_property", "scene": "s1", "object": "heroGroup", "property": "Blur"},
    {"op": "set_scene", "scene": "s1", "property": "Grade", "value": {"filter": "golden", "bloom": 0.4}},
    {"op": "add_track", "scene": "s1", "object": "heroGroup", "property": "Blur", "from": 0, "to": 8, "start": "1s", "end": "2s", "ease": "ease-in-out"},
    {"op": "clear_tracks", "scene": "s1", "object": "heroGroup", "property": "Blur"},
    {"op": "set_movie", "property": "Title", "value": "Updated Title"}
  ]
}
```
