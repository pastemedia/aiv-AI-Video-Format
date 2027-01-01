//! Lower actors, reusable local layers and a camera into ordinary parented tracks.
use super::*;
pub(super) mod coverage;
pub(super) mod facial;
pub(super) mod human;
mod robot;
pub(super) use robot::{FACES, asset};

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Component {
    pub(super) id: String,
    pub(super) layers: Vec<Layer>,
}

#[derive(Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PartOverride {
    pub hidden: Option<bool>,
    pub asset: Option<String>,
    pub text: Option<String>,
    pub color: Option<String>,
    pub gradient: Option<String>,
    pub center: Option<[f64; 2]>,
    pub size: Option<[f64; 2]>,
    pub pivot: Option<[f64; 2]>,
    pub rotation: Option<f64>,
    pub scale: Option<f64>,
    #[serde(rename = "scaleX")]
    pub scale_x: Option<f64>,
    #[serde(rename = "scaleY")]
    pub scale_y: Option<f64>,
    #[serde(rename = "shearX")]
    pub shear_x: Option<f64>,
    #[serde(rename = "shearY")]
    pub shear_y: Option<f64>,
    pub blur: Option<f64>,
    #[serde(rename = "z3d")]
    pub z3d: Option<f64>,
    #[serde(rename = "rotX")]
    pub rot_x: Option<f64>,
    #[serde(rename = "rotY")]
    pub rot_y: Option<f64>,
    #[serde(rename = "lipSync")]
    pub lip_sync: Option<anime3d::LipSyncDef>,
    pub opacity: Option<f64>,
    pub start: Option<f64>,
    pub end: Option<f64>,
    pub depth: Option<i32>,
    pub blend: Option<String>,
    pub fx: Option<aiv_ir::Fx>,
    pub lighting: Option<String>,
    #[serde(rename = "stepFrames")]
    pub step_frames: Option<u32>,
    pub preset: Option<String>,
    pub keys: Option<Vec<Key>>,
    #[serde(default)]
    pub overrides: std::collections::BTreeMap<String, PartOverride>,
}
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Expression {
    pub at: f64,
    pub name: String,
}
#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Camera {
    shots: Option<coverage::Sequence>,
    auto: Option<coverage::Pace>,
    pub frame: Option<Vec<String>>,
    pub padding: Option<f64>,
    pub follow: Option<String>,
    pub offset: Option<[f64; 2]>,
    #[serde(skip)]
    pub tracking: Vec<Key>,
    pub center: Option<[f64; 2]>,
    zoom: Option<f64>,
    rotation: Option<f64>,
    #[serde(default)]
    keys: Vec<CameraKey>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CameraKey {
    at: f64,
    pub center: Option<[f64; 2]>,
    zoom: Option<f64>,
    rotation: Option<f64>,
    ease: Option<String>,
}

impl Camera {
    pub(super) fn shift(mut self, center: [f64; 2], zoom: f64, duration: f64) -> Self {
        // Hold the two-shot, ease onto the listener, then hold their reaction.
        for (t, p, z) in [
            (0.28, self.center, self.zoom),
            (0.78, Some(center), Some(zoom)),
        ] {
            self.keys.push(CameraKey {
                at: duration * t,
                center: p,
                zoom: z,
                rotation: None,
                ease: None,
            });
        }
        self
    }
    pub(super) fn sweep([w, h]: [f64; 2], duration: f64) -> Self {
        Self {
            center: Some([0.46 * w, h / 2.]),
            zoom: Some(1.1),
            keys: vec![CameraKey {
                at: duration,
                center: Some([0.54 * w, h / 2.]),
                zoom: None,
                rotation: None,
                ease: None,
            }],
            ..Default::default()
        }
    }
    pub(super) fn shot(center: [f64; 2], zoom: f64, push: Option<f64>) -> Self {
        let mut camera = Self {
            center: Some(center),
            zoom: Some(zoom),
            ..Default::default()
        };
        if let Some(at) = push {
            camera.keys.push(CameraKey {
                at,
                zoom: Some(zoom * 1.045),
                center: None,
                rotation: None,
                ease: None,
            });
        }
        camera
    }
}
pub(super) fn validate_components(components: &[Component]) -> Result<()> {
    ensure!(components.len() <= 128, "maximum 128 components");
    let mut ids = BTreeSet::new();
    for c in components {
        aiv_language::id(&c.id)?;
        ensure!(
            c.id.len() <= 64 && ids.insert(&c.id) && !c.layers.is_empty(),
            "duplicate, empty or oversized component {}",
            c.id
        );
    }
    Ok(())
}
struct Writer<'a> {
    story: &'a Story,
    artwork: &'a mut human::Artwork,
    suppressed: &'a mut BTreeSet<String>,
    canvas: [u32; 2],
    duration: u64,
    count: &'a mut usize,
    body: &'a mut String,
    ids: BTreeSet<String>,
}

fn merge_part_override(target: &mut PartOverride, incoming: &PartOverride) {
    if incoming.hidden.is_some() {
        target.hidden = incoming.hidden;
    }
    if incoming.asset.is_some() {
        target.asset = incoming.asset.clone();
    }
    if incoming.text.is_some() {
        target.text = incoming.text.clone();
    }
    if incoming.color.is_some() {
        target.color = incoming.color.clone();
    }
    if incoming.gradient.is_some() {
        target.gradient = incoming.gradient.clone();
    }
    if incoming.center.is_some() {
        target.center = incoming.center;
    }
    if incoming.size.is_some() {
        target.size = incoming.size;
    }
    if incoming.pivot.is_some() {
        target.pivot = incoming.pivot;
    }
    if incoming.rotation.is_some() {
        target.rotation = incoming.rotation;
    }
    if incoming.scale.is_some() {
        target.scale = incoming.scale;
    }
    if incoming.scale_x.is_some() {
        target.scale_x = incoming.scale_x;
    }
    if incoming.scale_y.is_some() {
        target.scale_y = incoming.scale_y;
    }
    if incoming.shear_x.is_some() {
        target.shear_x = incoming.shear_x;
    }
    if incoming.shear_y.is_some() {
        target.shear_y = incoming.shear_y;
    }
    if incoming.blur.is_some() {
        target.blur = incoming.blur;
    }
    if incoming.z3d.is_some() {
        target.z3d = incoming.z3d;
    }
    if incoming.rot_x.is_some() {
        target.rot_x = incoming.rot_x;
    }
    if incoming.rot_y.is_some() {
        target.rot_y = incoming.rot_y;
    }
    if incoming.lip_sync.is_some() {
        target.lip_sync = incoming.lip_sync.clone();
    }
    if incoming.opacity.is_some() {
        target.opacity = incoming.opacity;
    }
    if incoming.start.is_some() {
        target.start = incoming.start;
    }
    if incoming.end.is_some() {
        target.end = incoming.end;
    }
    if incoming.depth.is_some() {
        target.depth = incoming.depth;
    }
    if incoming.blend.is_some() {
        target.blend = incoming.blend.clone();
    }
    if incoming.fx.is_some() {
        target.fx = incoming.fx.clone();
        target.lighting = None;
    }
    if incoming.lighting.is_some() {
        target.lighting = incoming.lighting.clone();
        target.fx = None;
    }
    if incoming.step_frames.is_some() {
        target.step_frames = incoming.step_frames;
    }
    if incoming.preset.is_some() {
        target.preset = incoming.preset.clone();
    }
    if incoming.keys.is_some() {
        target.keys = incoming.keys.clone();
    }
    for (k, v) in &incoming.overrides {
        match target.overrides.get_mut(k) {
            Some(existing) => merge_part_override(existing, v),
            None => {
                target.overrides.insert(k.clone(), v.clone());
            }
        }
    }
}

fn apply_overrides(
    component_id: &str,
    base_layers: &[Layer],
    overrides: &std::collections::BTreeMap<String, PartOverride>,
    suppressed: &mut BTreeSet<String>,
) -> Result<Vec<Layer>> {
    ensure!(
        overrides.len() <= 64,
        "component '{component_id}' exceeds maximum 64 overrides"
    );
    let mut layers = base_layers.to_vec();
    let known: BTreeSet<&str> = layers.iter().filter_map(|l| l.id.as_deref()).collect();
    for target in overrides.keys() {
        ensure!(
            known.contains(target.as_str()),
            "component '{component_id}' override targets unknown part '{target}'"
        );
    }

    // Collect hidden layer IDs and any transitive children parented to them.
    let mut hidden_ids: BTreeSet<String> = overrides
        .iter()
        .filter(|(_, ov)| ov.hidden == Some(true))
        .map(|(k, _)| k.clone())
        .collect();
    loop {
        let mut added = false;
        for layer in &layers {
            if let Some(pid) = &layer.parent
                && hidden_ids.contains(pid)
                && let Some(id) = &layer.id
                && hidden_ids.insert(id.clone())
            {
                added = true;
            }
        }
        if !added {
            break;
        }
    }

    let mut out = Vec::with_capacity(layers.len());
    for mut layer in layers.drain(..) {
        let is_hidden = layer.id.as_ref().is_some_and(|id| hidden_ids.contains(id))
            || layer
                .parent
                .as_ref()
                .is_some_and(|p| hidden_ids.contains(p));
        if is_hidden {
            if let Some(asset) = &layer.asset {
                suppressed.insert(asset.clone());
            }
            continue;
        }
        if let Some(part_id) = layer.id.clone()
            && let Some(ov) = overrides.get(&part_id)
        {
            if let Some(asset) = &ov.asset {
                if let Some(old) = &layer.asset
                    && old != asset
                {
                    suppressed.insert(old.clone());
                }
                layer.asset = Some(asset.clone());
            }
            if let Some(text) = &ov.text {
                layer.text = Some(text.clone());
            }
            if let Some(color) = &ov.color {
                layer.color = Some(color.clone());
            }
            if let Some(gradient) = &ov.gradient {
                layer.gradient = Some(gradient.clone());
            }
            if let Some(center) = ov.center {
                layer.center = Some(center);
            }
            if let Some(size) = ov.size {
                layer.size = Some(size);
            }
            if let Some(pivot) = ov.pivot {
                layer.pivot = Some(pivot);
            }
            if let Some(rotation) = ov.rotation {
                layer.rotation = Some(rotation);
            }
            if let Some(scale) = ov.scale {
                layer.scale = Some(scale);
            }
            if let Some(v) = ov.scale_x {
                layer.scale_x = Some(v);
            }
            if let Some(v) = ov.scale_y {
                layer.scale_y = Some(v);
            }
            if let Some(v) = ov.shear_x {
                layer.shear_x = Some(v);
            }
            if let Some(v) = ov.shear_y {
                layer.shear_y = Some(v);
            }
            if let Some(v) = ov.blur {
                layer.blur = Some(v);
            }
            if let Some(v) = ov.z3d {
                layer.z3d = Some(v);
            }
            if let Some(v) = ov.rot_x {
                layer.rot_x = Some(v);
            }
            if let Some(v) = ov.rot_y {
                layer.rot_y = Some(v);
            }
            if let Some(v) = &ov.lip_sync {
                layer.lip_sync = Some(v.clone());
            }
            if let Some(v) = ov.opacity {
                layer.opacity = Some(v);
            }
            if let Some(v) = ov.start {
                layer.start = Some(v);
            }
            if let Some(v) = ov.end {
                layer.end = Some(v);
            }
            if let Some(v) = ov.depth {
                layer.depth = v;
            }
            if let Some(v) = &ov.blend {
                layer.blend = Some(v.clone());
            }
            if let Some(v) = ov.step_frames {
                layer.step_frames = Some(v);
            }
            if let Some(v) = &ov.preset {
                layer.preset = Some(v.clone());
            }
            if let Some(preset) = &ov.lighting {
                ensure!(
                    ov.fx.is_none(),
                    "component '{component_id}' override '{part_id}' use lighting or fx, not both"
                );
                layer.fx = Some(cinema::lighting_fx(preset).with_context(|| {
                    format!("component '{component_id}' override '{part_id}'.lighting")
                })?);
            } else if let Some(fx) = &ov.fx {
                layer.fx = Some(fx.clone());
            }
            if let Some(keys) = &ov.keys {
                layer.keys = keys.clone();
            }
            if !ov.overrides.is_empty() {
                ensure!(
                    layer.kind == "component",
                    "component '{component_id}' nested overrides on '{part_id}' require kind component"
                );
                for (nk, nv) in &ov.overrides {
                    match layer.overrides.get_mut(nk) {
                        Some(existing) => merge_part_override(existing, nv),
                        None => {
                            layer.overrides.insert(nk.clone(), nv.clone());
                        }
                    }
                }
            }
            if cinema::is_group_container(&layer.kind)
                && (layer.fx.is_some()
                    || layer.blur.is_some()
                    || layer.keys.iter().any(|k| k.blur.is_some()))
            {
                layer.composite = true;
            }
        }
        out.push(layer);
    }
    Ok(out)
}
#[derive(Clone, Copy)]
struct Scope<'a> {
    root: Option<&'a str>,
    start: u64,
    end: u64,
    depth: usize,
}
fn seconds(ms: u64) -> f64 {
    ms as f64 / 1000.
}
fn group() -> Layer {
    Layer {
        kind: "group".into(),
        ..Layer::default()
    }
}
fn neg([x, y]: [f64; 2]) -> [f64; 2] {
    [-x, -y]
}

impl Writer<'_> {
    fn write(&mut self, id: &str, l: &Layer, copy: u32) -> Result<()> {
        *self.count += 1;
        ensure!(*self.count <= 4096, "story exceeds 4096 expanded layers");
        ensure!(
            id.len() <= 512 && self.ids.insert(id.to_owned()),
            "duplicate layer id or oversized name {id}"
        );
        ensure!(l.keys.len() <= 128, "maximum 128 keys");
        l.emit(
            self.body,
            id,
            copy,
            self.canvas,
            self.duration,
            &self.story.painted,
        )?;
        ensure!(
            self.body.len() <= 8 * 1024 * 1024,
            "expanded story exceeds 8 MiB"
        );
        Ok(())
    }
    fn camera(&mut self, c: &Camera, layers: &[Layer]) -> Result<()> {
        let middle = self.canvas.map(|v| f64::from(v) / 2.);
        let mut view = Layer {
            center: Some(middle),
            scale: c.zoom,
            rotation: c.rotation.map(|v| -v),
            ..group()
        };
        let mut pan = Layer {
            center: Some(neg(c.center.unwrap_or(middle))),
            parent: Some("cameraView".into()),
            ..group()
        };
        ensure!(c.keys.len() <= 128, "maximum 128 camera keys");
        let mut last = 0;
        for k in &c.keys {
            let at = ms(k.at)?;
            ensure!(
                at > last && at <= self.duration,
                "camera key times must increase within the scene"
            );
            last = at;
            let key = Key {
                at: k.at,
                ease: k.ease.clone(),
                ..Key::default()
            };
            if let Some(center) = k.center {
                pan.keys.push(Key {
                    center: Some(neg(center)),
                    ..key.clone()
                });
            }
            if k.zoom.is_some() || k.rotation.is_some() {
                view.keys.push(Key {
                    scale: k.zoom,
                    rotation: k.rotation.map(|v| -v),
                    ..key
                });
            } else {
                ensure!(
                    k.center.is_some(),
                    "camera key needs center, zoom or rotation"
                );
            }
        }
        if let Some((first, rest)) = c.tracking.split_first() {
            ensure!(
                c.center.is_none() && pan.keys.is_empty(),
                "follow replaces camera center and center keys"
            );
            pan.center = first.center.map(neg);
            pan.keys = rest
                .iter()
                .map(|k| Key {
                    center: k.center.map(neg),
                    ..k.clone()
                })
                .collect();
        }
        self.write("cameraView", &view, 0)?;
        self.write("cameraPan", &pan, 0)?;
        let mut factors = BTreeSet::new();
        for factor in layers.iter().filter_map(|l| l.parallax) {
            ensure!((0.0..=4.).contains(&factor), "parallax must be 0–4");
            if factor == 1. || !factors.insert(factor.to_bits()) {
                continue;
            }
            let mut plane = pan.clone();
            let adjust =
                |v: [f64; 2]| std::array::from_fn(|i| (v[i] + middle[i]) * factor - middle[i]);
            plane.center = plane.center.map(adjust);
            for key in &mut plane.keys {
                key.center = key.center.map(adjust);
            }
            self.write(&format!("cameraPlane{}", factor.to_bits()), &plane, 0)?;
        }
        Ok(())
    }
    fn layers(&mut self, layers: &[Layer], scope: Scope, camera: bool) -> Result<()> {
        ensure!(
            scope.depth <= 8,
            "component cycle or nesting exceeds 8 levels"
        );
        let mut ordered: Vec<_> = layers.iter().enumerate().collect();
        ordered.sort_by(|(_, a), (_, b)| {
            a.depth
                .cmp(&b.depth)
                .then_with(|| b.z.unwrap_or_default().total_cmp(&a.z.unwrap_or_default()))
        });
        for (j, l) in ordered {
            ensure!(
                l.beat.is_none(),
                "beat requires a scene layer or component instance"
            );
            ensure!(
                l.parallax.is_none() || (camera && !l.fixed && l.parent.is_none()),
                "parallax needs a scene camera and an unparented world layer"
            );
            ensure!(
                l.z.is_none() && !l.cast && l.mirror.is_none() || scope.root.is_none(),
                "z and cast require scene layers"
            );
            let base = name(l.id.as_deref(), "layer", j)?;
            let prefix = scope.root.map(|id| format!("{id}__")).unwrap_or_default();
            let parent = if let Some(z) = l.z {
                Some(lens::plane_id(z))
            } else if let Some(p) = &l.parent {
                ensure!(!l.fixed, "only roots may be fixed");
                ensure!(p.len() <= 64, "parent name exceeds 64 bytes");
                Some(format!("{prefix}{}", aiv_language::id(p)?))
            } else if let Some(root) = scope.root {
                ensure!(!l.fixed, "set fixed on the component instance");
                Some(root.to_owned())
            } else if camera && !l.fixed {
                Some(match l.parallax {
                    Some(v) if v != 1. => format!("cameraPlane{}", v.to_bits()),
                    _ => "cameraPan".into(),
                })
            } else {
                None
            };
            let copies = l.count.unwrap_or(1);
            ensure!(
                (1..=128).contains(&copies) && l.keys.len() <= 128,
                "layers[{j}] maximum 128 copies or keys"
            );
            for copy in 0..copies {
                let suffix = if copy == 0 {
                    String::new()
                } else {
                    format!("_{}", copy + 1)
                };
                let id = format!("{prefix}{base}{suffix}");
                let mut item = l.clone();
                item.parent = parent.clone();
                if let Some(mask) = &l.mask {
                    item.mask = Some(format!("{prefix}{}", aiv_language::id(mask)?));
                }
                if item.center.is_none() && (scope.root.is_some() || l.parent.is_some()) {
                    item.center = Some([0., 0.]);
                }
                let offset = scope.start + ms(item.start.unwrap_or(0.))?;
                let start = offset + ms(item.delay.unwrap_or(0.))? * u64::from(copy);
                let end = scope.start + ms(item.end.unwrap_or(seconds(scope.end - scope.start)))?;
                ensure!(
                    start < end && end <= scope.end,
                    "layers[{j}] {id} exceeds its parent interval"
                );
                effects::animate(&mut item, &self.story.presets, [0., 0.], end - start)?;
                item.start = Some(seconds(offset));
                item.end = Some(seconds(end));
                if let Some(mut shade) = item.shade.take() {
                    shade.parent = Some(id.clone());
                    shade.start = Some(seconds(start));
                    shade.end = Some(seconds(end));
                    self.write(&format!("{id}__shade"), &shade, 0)?;
                }
                self.item(
                    item,
                    &id,
                    copy,
                    Scope {
                        root: Some(&id),
                        start,
                        end,
                        depth: scope.depth + 1,
                    },
                )
                .with_context(|| format!("layers[{j}] ({id})"))?;
            }
        }
        Ok(())
    }
    fn item(&mut self, mut l: Layer, id: &str, copy: u32, scope: Scope) -> Result<()> {
        ensure!(l.moves.is_none(), "moves require a scene character");
        if l.wardrobe.is_some() || l.facing.is_some() || !l.turns.is_empty() {
            ensure!(
                l.kind == "character"
                    && self
                        .story
                        .characters
                        .iter()
                        .any(|c| Some(&c.id) == l.character.as_ref() && c.human.is_some()),
                "wardrobe, facing and turns require a human character"
            );
        }
        ensure!(
            l.action.is_none() || l.kind == "character",
            "action requires character"
        );
        ensure!(
            l.component.is_none() || l.kind == "component",
            "component name requires kind component"
        );
        ensure!(
            l.overrides.is_empty() || l.kind == "component",
            "overrides require kind component"
        );
        ensure!(
            (l.expression.is_none() && l.expressions.is_empty() && l.facial.is_none())
                || matches!(l.kind.as_str(), "character" | "face"),
            "expressions require character or face"
        );
        ensure!(
            l.walk_path.is_none() && l.look_at.is_none() && l.reach.is_none() && l.voice.is_none(),
            "walkPath, lookAt, reach and voice need a scene character"
        );
        ensure!(
            l.character.is_none() || l.kind == "character",
            "character definition requires kind character"
        );
        ensure!(
            (l.pose.is_none() && l.head.is_none() && l.beats.is_empty()) || l.kind == "character",
            "pose, head and beats require character"
        );
        if let Some((alias, len)) = &l.drive.clip {
            writeln!(
                self.body,
                "  Clip {alias} from {}ms to {}ms mix {{\"voice\":true}}",
                scope.start,
                scope.start + len
            )?;
        }
        ensure!(
            l.kind == "particles" || (l.seed.is_none() && l.effect.is_none() && l.amount.is_none()),
            "effect, seed and amount require particles"
        );
        ensure!(l.routine.is_none(), "routine requires a scene character");
        if l.gesture.is_some() || l.left_gesture.is_some() || !l.hand_cues.is_empty() {
            ensure!(
                l.kind == "character"
                    && self
                        .story
                        .characters
                        .iter()
                        .any(|c| Some(&c.id) == l.character.as_ref() && c.human.is_some()),
                "gestures require a human character"
            );
        }
        ensure!(l.body.is_none(), "body requires a scene layer");
        ensure!(
            !l.natural || l.kind == "character",
            "natural requires a character"
        );
        ensure!(!l.cloth || l.kind == "rect", "cloth requires a rectangle");
        ensure!(
            l.kind == "vector"
                || (l.d.is_none()
                    && l.tween.is_none()
                    && l.morph.is_none()
                    && l.draw.is_none()
                    && l.reflection.is_none()
                    && l.stroke.is_none()),
            "d, tween, morph, draw, reflection and stroke need kind vector"
        );
        ensure!(
            l.kind == "texture" || l.material.is_none(),
            "material needs kind texture"
        );
        ensure!(
            l.placement.is_none(),
            "placement requires a scene media layer"
        );
        ensure!(
            l.kind == "rig" || (l.rig.is_none() && l.cycles.is_none()),
            "rig and cycles require kind rig"
        );
        match l.kind.as_str() {
            "rig" => {
                let parts = puppet::expand(
                    self.story,
                    &l,
                    self.canvas,
                    scope.end - scope.start,
                    self.artwork,
                )?;
                l.kind = "group".into();
                self.write(id, &l, copy)?;
                self.layers(&parts, scope, false)
            }
            "image" if !l.sequence.is_empty() => {
                let parts = std::mem::take(&mut l.sequence);
                l.kind = "group".into();
                l.asset = None;
                l.size = None;
                self.write(id, &l, copy)?;
                self.layers(&parts, scope, false)
            }
            "texture" | "vector" | "media" => {
                let parts = if l.kind == "media" {
                    ensure!(
                        !l.sequence.is_empty(),
                        "media requires a scene layer or scene template"
                    );
                    l.kind = "group".into();
                    std::mem::take(&mut l.sequence)
                } else {
                    visual::expand(
                        &self.story.tweens,
                        &mut l,
                        scope.end - scope.start,
                        self.story.fps.unwrap_or(30),
                        self.artwork,
                    )?
                };
                self.write(id, &l, copy)?;
                for mut part in parts {
                    let child = format!("{id}__{}", part.id.as_deref().unwrap());
                    part.parent = Some(id.into());
                    part.start = Some(seconds(scope.start + ms(part.start.unwrap_or_default())?));
                    part.end = Some(seconds(scope.start + ms(part.end.unwrap())?));
                    self.write(&child, &part, 0)?;
                }
                Ok(())
            }
            "rect" if l.cloth => {
                let strips = physics::cloth(&mut l, scope.end - scope.start)?;
                l.kind = "group".into();
                self.write(id, &l, copy)?;
                self.layers(&strips, scope, false)
            }
            "particles" => {
                let particles = effects::particles(&mut l, self.canvas, scope.end - scope.start)?;
                l.kind = "group".into();
                self.write(id, &l, copy)?;
                self.layers(&particles, scope, false)
            }
            "component" => {
                let key = l.component.as_deref().context("missing component name")?;
                let story = self.story;
                let c = story
                    .components
                    .iter()
                    .find(|c| c.id == key)
                    .with_context(|| format!("unknown component {key}"))?;
                let overrides = std::mem::take(&mut l.overrides);
                l.kind = "group".into();
                self.write(id, &l, copy)?;
                if overrides.is_empty() {
                    self.layers(&c.layers, scope, false)
                } else {
                    let expanded = apply_overrides(key, &c.layers, &overrides, self.suppressed)?;
                    self.layers(&expanded, scope, false)
                }
            }
            "character" | "face" => {
                let parts = if l.kind == "character" {
                    let mut parts = robot::parts(&l, scope.end - scope.start)?;
                    if let Some(key) = &l.character {
                        let skin = self
                            .story
                            .characters
                            .iter()
                            .find(|c| &c.id == key)
                            .with_context(|| format!("unknown character {key}"))?;
                        if let Some(style) = &skin.human {
                            let mut dressed;
                            let style = if let Some(key) = &l.wardrobe {
                                dressed = style.clone();
                                dressed.wear(&self.story.wardrobes, key)?;
                                dressed.validate()?;
                                &dressed
                            } else {
                                style
                            };
                            let duration = scope.end - scope.start;
                            if l.facing.is_some() || !l.turns.is_empty() {
                                human::views::dress(style, &l, &mut parts, duration, self.artwork)?;
                            } else {
                                human::dress(style, &l, &mut parts, duration, self.artwork, &[]);
                            }
                        } else {
                            skin.apply(&mut parts);
                        }
                    }
                    parts
                } else if facial::enabled(&l) {
                    facial::draw(
                        &l,
                        scope.end - scope.start,
                        &self.story.face_presets,
                        self.artwork,
                    )?
                } else {
                    let mut face = robot::faces(&l, scope.end - scope.start)?;
                    if l.human_face {
                        human::face(&mut face, self.artwork);
                    }
                    face
                };
                l.kind = "group".into();
                self.write(id, &l, copy)?;
                self.layers(&parts, scope, false)
            }
            _ => self.write(id, &l, copy),
        }
    }
}

pub(super) struct EmitState<'a> {
    pub count: &'a mut usize,
    pub body: &'a mut String,
    pub artwork: &'a mut human::Artwork,
    pub suppressed: &'a mut BTreeSet<String>,
}

pub(super) fn emit(
    story: &Story,
    s: &Scene,
    canvas: [u32; 2],
    duration: u64,
    out: &mut EmitState<'_>,
) -> Result<()> {
    let mut writer = Writer {
        artwork: out.artwork,
        suppressed: out.suppressed,
        story,
        canvas,
        duration,
        count: out.count,
        body: out.body,
        ids: BTreeSet::new(),
    };
    if let Some(lens) = &s.lens {
        let mut planes = BTreeSet::new();
        for z in s.layers.iter().filter_map(|l| l.z) {
            if planes.insert(z.to_bits()) {
                ensure!(planes.len() <= 64, "maximum 64 lens planes");
                writer.write(&lens::plane_id(z), &lens.plane(z, canvas, duration)?, 0)?;
            }
        }
    }
    if let Some(c) = &s.camera {
        writer.camera(c, &s.layers).context("camera")?;
    }
    writer.layers(
        &s.layers,
        Scope {
            root: None,
            start: 0,
            end: duration,
            depth: 0,
        },
        s.camera.is_some(),
    )
}

// Fit the moving subjects' collective bounds, changing both pan and zoom.
// Authoring only: the renderer receives the usual cameraView and cameraPan groups.
pub(super) fn compose(scene: &mut Scene, size: [u32; 2]) -> Result<()> {
    let Some(camera) = scene.camera.as_mut() else {
        return Ok(());
    };
    let Some(ids) = &camera.frame else {
        ensure!(camera.padding.is_none(), "camera padding requires frame");
        return Ok(());
    };
    let pad = camera.padding.unwrap_or(0.12);
    ensure!(
        (1..=16).contains(&ids.len()) && (0.0..=0.4).contains(&pad),
        "frame needs 1–16 subjects and padding 0–0.4"
    );
    ensure!(
        camera.follow.is_none()
            && camera.center.is_none()
            && camera.zoom.is_none()
            && camera.rotation.is_none()
            && camera.keys.is_empty()
            && camera.offset.is_none(),
        "frame replaces other camera controls"
    );
    let [w, h] = size.map(f64::from);
    let mut targets = vec![];
    let mut seen = BTreeSet::new();
    for id in ids {
        let l = scene
            .layers
            .iter()
            .find(|l| l.id.as_ref() == Some(id))
            .with_context(|| format!("unknown camera subject {id}"))?;
        ensure!(
            seen.insert(id)
                && l.parent.is_none()
                && !l.fixed
                && l.count.unwrap_or(1) == 1
                && l.parallax.unwrap_or(1.) == 1.
                && !matches!(l.kind.as_str(), "group" | "particles"),
            "frame needs distinct world-space subjects"
        );
        let mut extent = world::extent(l);
        let init_scale = l.scale.unwrap_or(1.);
        scalar(2, init_scale)?;
        let mut scale = init_scale;
        for k in &l.keys {
            if let Some(s) = k.scale {
                scalar(2, s)?;
                scale = scale.max(s);
            }
        }
        if l.rotation.unwrap_or(0.) != 0. || l.keys.iter().any(|k| k.rotation.is_some()) {
            extent = [extent[0].hypot(extent[1]); 2];
        }
        targets.push((
            l,
            extent.map(|v| v * scale * 0.5),
            ms(l.start.unwrap_or(0.))?,
        ));
    }
    let duration = ms(scene.duration)?;
    let n = duration.div_ceil(80).clamp(1, 128);
    for step in 0..=n {
        let t = (step * duration + n / 2) / n;
        let mut lo = [f64::INFINITY; 2];
        let mut hi = [f64::NEG_INFINITY; 2];
        for &(l, r, start) in &targets {
            let p = motion::sample(l, t.saturating_sub(start) as f64, [w / 2., h / 2.]);
            for j in 0..2 {
                lo[j] = lo[j].min(p[j] - r[j]);
                hi[j] = hi[j].max(p[j] + r[j]);
            }
        }
        let span_x = (hi[0] - lo[0]).max(1.);
        let span_y = (hi[1] - lo[1]).max(1.);
        let zoom = ((1. - 2. * pad) * (w / span_x).min(h / span_y)).clamp(0.001, 3.);
        let center = Some(std::array::from_fn(|j| (lo[j] + hi[j]) / 2.));
        if step == 0 {
            camera.center = center;
            camera.zoom = Some(zoom);
        } else {
            camera.keys.push(CameraKey {
                at: seconds(t),
                center,
                zoom: Some(zoom),
                rotation: None,
                ease: Some("linear".into()),
            });
        }
    }
    Ok(())
}
