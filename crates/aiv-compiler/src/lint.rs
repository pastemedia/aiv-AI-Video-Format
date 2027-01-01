//! Deterministic spatial layout inspector and pre-render continuity/audio linter.
//!
//! Designed for AI-native authoring loops: gives any LLM or MCP agent exact computed
//! world bounding boxes, joint pivots, rig-gap detection, text safe-margin checks,
//! and audio loudness/clipping diagnostics without requiring manual pixel math.
use super::Project;
use aiv_ir::{Movie, Node, Pose, Scene, Shape};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

const TICKS: f64 = 48_000.0;

#[derive(Clone, Debug, Serialize)]
pub struct Box2D {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Box2D {
    fn from_corners(pts: &[[f64; 2]]) -> Self {
        let mut min_x = f64::INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        for &[x, y] in pts {
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
        }
        Self {
            x: (min_x * 10.0).round() / 10.0,
            y: (min_y * 10.0).round() / 10.0,
            w: ((max_x - min_x).max(0.0) * 10.0).round() / 10.0,
            h: ((max_y - min_y).max(0.0) * 10.0).round() / 10.0,
        }
    }

    fn union(&self, other: &Self) -> Self {
        let x0 = self.x.min(other.x);
        let y0 = self.y.min(other.y);
        let x1 = (self.x + self.w).max(other.x + other.w);
        let y1 = (self.y + self.h).max(other.y + other.h);
        Self {
            x: (x0 * 10.0).round() / 10.0,
            y: (y0 * 10.0).round() / 10.0,
            w: ((x1 - x0).max(0.0) * 10.0).round() / 10.0,
            h: ((y1 - y0).max(0.0) * 10.0).round() / 10.0,
        }
    }

    /// Minimum Euclidean gap between two axis-aligned boxes (0.0 if overlapping or touching).
    pub fn gap(&self, other: &Self) -> f64 {
        let dx = (self.x - (other.x + other.w))
            .max(other.x - (self.x + self.w))
            .max(0.0);
        let dy = (self.y - (other.y + other.h))
            .max(other.y - (self.y + self.h))
            .max(0.0);
        dx.hypot(dy)
    }

    pub fn intersects(&self, other: &Self) -> bool {
        self.x < other.x + other.w
            && self.x + self.w > other.x
            && self.y < other.y + other.h
            && self.y + self.h > other.y
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct NodeLayout {
    pub id: String,
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    pub depth: i32,
    pub visible: bool,
    pub opacity: f64,
    pub composite: bool,
    pub pivot_world: [f64; 2],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bounds: Option<Box2D>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub asset: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct AudioStats {
    pub has_audio: bool,
    pub peak: f64,
    pub peak_dbfs: f64,
    pub rms_dbfs: f64,
    pub clipped_samples: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct FrameLayout {
    pub time_sec: f64,
    pub scene_id: String,
    pub scene_local_sec: f64,
    pub canvas: [u32; 2],
    pub nodes: Vec<NodeLayout>,
    pub audio: AudioStats,
}

#[derive(Clone, Debug, Serialize)]
pub struct LintIssue {
    pub severity: String,
    pub code: String,
    pub scene: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub object: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time_sec: Option<f64>,
    pub message: String,
    pub suggestion: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct LintReport {
    pub ok: bool,
    pub errors: usize,
    pub warnings: usize,
    pub duration_sec: f64,
    pub scenes: usize,
    pub audio: AudioStats,
    pub issues: Vec<LintIssue>,
}

fn active_scene(movie: &Movie, tick: f64) -> Option<(&Scene, f64)> {
    let clamped = tick.clamp(0.0, movie.duration.saturating_sub(1) as f64);
    movie
        .scene_at(clamped)
        .map(|s| (s, clamped - s.start as f64))
}

fn local_half_extents(node: &Node) -> Option<(f64, f64, [f64; 2])> {
    let pivot = node.pivot.unwrap_or([0.0, 0.0]);
    match &node.shape {
        Shape::Group {} => None,
        Shape::Circle(radius) => Some((*radius, *radius, pivot)),
        Shape::Rect(size) | Shape::Image { size, .. } | Shape::Mesh { size, .. } => {
            Some((size[0] * 0.5, size[1] * 0.5, pivot))
        }
        Shape::Text { value, size, .. } => {
            let tracking = node.typography.as_ref().map_or(0.0, |t| t.tracking);
            let leading = node
                .typography
                .as_ref()
                .and_then(|t| t.leading)
                .unwrap_or(1.15);
            let lines: Vec<&str> = value.lines().collect();
            let line_count = lines.len().max(1) as f64;
            let max_chars = lines
                .iter()
                .map(|l| l.chars().count())
                .max()
                .unwrap_or(1)
                .max(1) as f64;
            let w = (max_chars * (size * 0.56) + (max_chars - 1.0).max(0.0) * tracking).max(*size);
            let h = (line_count * size * leading).max(*size);
            let align = node
                .typography
                .as_ref()
                .and_then(|t| t.align.as_deref())
                .unwrap_or("center");
            let x_shift = match align {
                "left" => -w * 0.5,
                "right" => w * 0.5,
                _ => 0.0,
            };
            Some((w * 0.5, h * 0.5, [pivot[0] + x_shift, pivot[1]]))
        }
    }
}

fn project_3d_point(
    cam: &aiv_ir::Camera3DState,
    canvas: [u32; 2],
    world: [f64; 3],
) -> Option<[f64; 2]> {
    let mw = f64::from(canvas[0]);
    let mh = f64::from(canvas[1]);
    let focal = (mh * 0.5) / (cam.fov.clamp(10.0, 150.0) * 0.5).to_radians().tan();
    let rel = [
        world[0] - cam.x,
        world[1] - cam.y,
        world[2] - (focal + cam.z),
    ];
    // Inverse of R_y(yaw) * R_x(pitch) * R_z(roll) = R_z(-roll) * R_x(-pitch) * R_y(-yaw)
    let (sy, cy) = (-cam.yaw).to_radians().sin_cos();
    let x1 = cy * rel[0] + sy * rel[2];
    let y1 = rel[1];
    let z1 = -sy * rel[0] + cy * rel[2];
    let (sx, cx) = (-cam.pitch).to_radians().sin_cos();
    let x2 = x1;
    let y2 = cx * y1 - sx * z1;
    let z2 = sx * y1 + cx * z1;
    let (sr, cr) = (-cam.roll).to_radians().sin_cos();
    let cx_p = cr * x2 - sr * y2;
    let cy_p = sr * x2 + cr * y2;
    let depth = -z2;
    if depth <= 1.0 {
        return None;
    }
    let inv = focal / depth;
    Some([cx_p * inv + mw * 0.5, cy_p * inv + mh * 0.5])
}

fn node_local_to_world_3d(pose: &Pose, canvas: [u32; 2], [lx, ly]: [f64; 2]) -> [f64; 3] {
    let ax = pose.matrix[0] * lx + pose.matrix[1] * ly;
    let ay = pose.matrix[2] * lx + pose.matrix[3] * ly;
    let (sx, cx) = pose.rot_x.to_radians().sin_cos();
    let (sy, cy) = pose.rot_y.to_radians().sin_cos();
    let y1 = cx * ay;
    let z1 = sx * ay;
    let rx = cy * ax + sy * z1;
    let ry = y1;
    let rz = -sy * ax + cy * z1;
    [
        pose.joint[0] - f64::from(canvas[0]) * 0.5 + rx,
        pose.joint[1] - f64::from(canvas[1]) * 0.5 + ry,
        pose.z + rz,
    ]
}

fn node_world_box_projected(
    node: &Node,
    pose: &Pose,
    canvas: [u32; 2],
    cam3d: Option<&aiv_ir::Camera3DState>,
) -> Option<Box2D> {
    let (hw, hh, pivot) = local_half_extents(node)?;
    let corners = [
        [-hw - pivot[0], -hh - pivot[1]],
        [hw - pivot[0], -hh - pivot[1]],
        [hw - pivot[0], hh - pivot[1]],
        [-hw - pivot[0], hh - pivot[1]],
    ];
    let mapped: Vec<[f64; 2]> = if let Some(cam) = cam3d {
        corners
            .iter()
            .filter_map(|&p| project_3d_point(cam, canvas, node_local_to_world_3d(pose, canvas, p)))
            .collect()
    } else {
        corners.iter().map(|&p| pose.map(p)).collect()
    };
    if mapped.is_empty() {
        return None;
    }
    Some(Box2D::from_corners(&mapped))
}

fn shape_kind(node: &Node) -> &'static str {
    match &node.shape {
        Shape::Group {} => "group",
        Shape::Circle(_) => "circle",
        Shape::Rect(_) => match node.form.as_deref() {
            Some("light") => "light",
            Some(f) if !f.is_empty() => "shape",
            _ => "rect",
        },
        Shape::Image { .. } => "image",
        Shape::Mesh { .. } => "mesh",
        Shape::Text { .. } => "text",
    }
}

fn audio_stats(project: &Project) -> AudioStats {
    let has_clips =
        !project.movie.audio.is_empty() || project.movie.scenes.iter().any(|s| !s.audio.is_empty());
    if !has_clips || project.movie.duration == 0 {
        return AudioStats {
            has_audio: false,
            peak: 0.0,
            peak_dbfs: -96.0,
            rms_dbfs: -96.0,
            clipped_samples: 0,
        };
    }
    let Ok(waves) = aiv_audio::sources(&project.movie, &project.assets) else {
        return AudioStats {
            has_audio: true,
            peak: 0.0,
            peak_dbfs: -96.0,
            rms_dbfs: -96.0,
            clipped_samples: 0,
        };
    };
    // Sample up to 6 seconds evenly across the movie (fast even for long films).
    let total_ticks = project.movie.duration;
    let chunk_frames = 4800usize; // 0.1s per sample window
    let windows = ((total_ticks as usize) / chunk_frames).clamp(1, 60);
    let step = (total_ticks as usize / windows).max(1);
    let mut buf = vec![0i16; chunk_frames * 2];
    let mut max_abs = 0i32;
    let mut sum_sq = 0.0f64;
    let mut count = 0usize;
    let mut clipped = 0usize;
    for w in 0..windows {
        let start = (w * step) as u64;
        if start >= total_ticks {
            break;
        }
        let frames = (total_ticks - start).min(chunk_frames as u64) as usize;
        let slice = &mut buf[..frames * 2];
        slice.fill(0);
        aiv_audio::mix_into(&project.movie, &waves, start, slice);
        for &s in slice.iter() {
            let a = i32::from(s).abs();
            if a > max_abs {
                max_abs = a;
            }
            if a >= 32760 {
                clipped += 1;
            }
            let nf = f64::from(s) / 32768.0;
            sum_sq += nf * nf;
            count += 1;
        }
    }
    let peak = f64::from(max_abs) / 32768.0;
    let rms = if count > 0 {
        (sum_sq / count as f64).sqrt()
    } else {
        0.0
    };
    let to_db = |v: f64| {
        if v <= 1e-5 {
            -96.0
        } else {
            (20.0 * v.log10() * 10.0).round() / 10.0
        }
    };
    AudioStats {
        has_audio: true,
        peak: (peak * 1000.0).round() / 1000.0,
        peak_dbfs: to_db(peak),
        rms_dbfs: to_db(rms),
        clipped_samples: clipped,
    }
}

fn inspect_frame_inner(project: &Project, time_sec: f64, with_audio: bool) -> FrameLayout {
    let movie = &project.movie;
    let audio = if with_audio {
        audio_stats(project)
    } else {
        AudioStats {
            has_audio: aiv_audio::has_audio(movie),
            peak: 0.0,
            peak_dbfs: -96.0,
            rms_dbfs: -96.0,
            clipped_samples: 0,
        }
    };
    let tick = (time_sec.max(0.0) * TICKS).min(movie.duration.saturating_sub(1) as f64);
    let Some((scene, local)) = active_scene(movie, tick) else {
        return FrameLayout {
            time_sec,
            scene_id: String::new(),
            scene_local_sec: 0.0,
            canvas: movie.size,
            nodes: vec![],
            audio,
        };
    };
    let poses = scene.poses_with_fps(local, movie.fps).unwrap_or_default();
    let cam_state = scene.camera3d.as_ref().map(|c| c.at(local)).or_else(|| {
        (poses.iter().any(Pose::has_3d)
            || scene
                .nodes
                .iter()
                .any(|n| matches!(n.shape, Shape::Mesh { .. })))
        .then(|| aiv_ir::Camera3D::default().at(local))
    });
    let mask_sources: BTreeSet<&str> = scene
        .nodes
        .iter()
        .filter_map(|n| n.mask.as_deref())
        .collect();

    let in_span = |n: &Node, t: f64| {
        n.span
            .as_ref()
            .is_none_or(|s| t >= s.start as f64 && t < s.end as f64)
    };
    let mut leaf_boxes: BTreeMap<String, Box2D> = BTreeMap::new();
    for (i, n) in scene.nodes.iter().enumerate() {
        let Some(p) = poses.get(i) else { continue };
        let use_cam = cam_state.as_ref().filter(|_| {
            scene.camera3d.is_some() || p.has_3d() || matches!(n.shape, Shape::Mesh { .. })
        });
        if in_span(n, local)
            && p.opacity > 0.001
            && !mask_sources.contains(n.id.as_str())
            && let Some(b) = node_world_box_projected(n, p, movie.size, use_cam)
        {
            leaf_boxes.insert(n.id.clone(), b);
        }
    }

    // Aggregate group bounding boxes bottom-up.
    let mut group_boxes: BTreeMap<String, Box2D> = BTreeMap::new();
    let parent_of: BTreeMap<&str, &str> = scene
        .nodes
        .iter()
        .filter_map(|n| n.parent.as_deref().map(|p| (n.id.as_str(), p)))
        .collect();
    for (id, b) in &leaf_boxes {
        let mut cur = id.as_str();
        while let Some(&par) = parent_of.get(cur) {
            group_boxes
                .entry(par.to_owned())
                .and_modify(|acc| *acc = acc.union(b))
                .or_insert_with(|| b.clone());
            cur = par;
        }
    }

    let mut nodes = Vec::with_capacity(scene.nodes.len());
    for (i, n) in scene.nodes.iter().enumerate() {
        let Some(p) = poses.get(i) else { continue };
        let is_mask = mask_sources.contains(n.id.as_str());
        let bounds = match n.shape {
            Shape::Group {} => group_boxes.get(&n.id).cloned(),
            _ => leaf_boxes.get(&n.id).cloned(),
        };
        let (text, asset) = match &n.shape {
            Shape::Text { value, .. } => (Some(value.clone()), None),
            Shape::Image { asset, .. } | Shape::Mesh { asset, .. } => (None, Some(asset.clone())),
            _ => (None, None),
        };
        let use_cam = cam_state.as_ref().filter(|_| {
            scene.camera3d.is_some() || p.has_3d() || matches!(n.shape, Shape::Mesh { .. })
        });
        let pivot_pt = if let Some(cam) = use_cam {
            project_3d_point(
                cam,
                movie.size,
                [
                    p.joint[0] - f64::from(movie.size[0]) * 0.5,
                    p.joint[1] - f64::from(movie.size[1]) * 0.5,
                    p.z,
                ],
            )
            .unwrap_or(p.joint)
        } else {
            p.joint
        };
        nodes.push(NodeLayout {
            id: n.id.clone(),
            kind: shape_kind(n).to_owned(),
            parent: n.parent.clone(),
            depth: n.layer as i32,
            visible: in_span(n, local) && p.opacity > 0.001 && !is_mask,
            opacity: (p.opacity * 1000.0).round() / 1000.0,
            composite: n.composite,
            pivot_world: [
                (pivot_pt[0] * 10.0).round() / 10.0,
                (pivot_pt[1] * 10.0).round() / 10.0,
            ],
            bounds,
            text,
            asset,
        });
    }

    FrameLayout {
        time_sec: (tick / TICKS * 1000.0).round() / 1000.0,
        scene_id: scene.id.clone(),
        scene_local_sec: (local / TICKS * 1000.0).round() / 1000.0,
        canvas: movie.size,
        nodes,
        audio,
    }
}

/// Evaluate exact world-space bounding boxes, pivots, visibility, and audio stats at `time_sec`.
pub fn inspect_frame(project: &Project, time_sec: f64) -> FrameLayout {
    inspect_frame_inner(project, time_sec, true)
}

/// Fast frame layout evaluation for interactive hit-testing (skips 6-second audio peak scanning).
pub fn inspect_frame_layout(project: &Project, time_sec: f64) -> FrameLayout {
    inspect_frame_inner(project, time_sec, false)
}

/// Run deterministic spatial, rig-connectivity, framing, and audio linting across the movie.
pub fn lint(project: &Project) -> LintReport {
    let movie = &project.movie;
    let [cw, ch] = [f64::from(movie.size[0]), f64::from(movie.size[1])];
    let canvas_box = Box2D {
        x: 0.0,
        y: 0.0,
        w: cw,
        h: ch,
    };
    let mut issues = Vec::new();
    let audio = audio_stats(project);

    for scene in &movie.scenes {
        let dur_ticks = scene.end.saturating_sub(scene.start);
        if dur_ticks == 0 {
            continue;
        }
        let dur_sec = dur_ticks as f64 / TICKS;
        let mask_sources: BTreeSet<&str> = scene
            .nodes
            .iter()
            .filter_map(|n| n.mask.as_deref())
            .collect();
        let visual_count = scene
            .nodes
            .iter()
            .filter(|n| {
                !matches!(n.shape, Shape::Group {}) && !mask_sources.contains(n.id.as_str())
            })
            .count();
        if visual_count == 0 {
            issues.push(LintIssue {
                severity: "warning".into(),
                code: "EMPTY_SCENE".into(),
                scene: scene.id.clone(),
                object: None,
                time_sec: Some(scene.start as f64 / TICKS),
                message: format!("Scene '{}' contains no visible visual layers.", scene.id),
                suggestion: "Add background, character, or prop layers to the scene.".into(),
            });
            continue;
        }

        // Sample up to 6 representative local timestamps across the scene.
        let mut samples = vec![
            (dur_sec * 0.05).min(0.15),
            dur_sec * 0.35,
            dur_sec * 0.65,
            (dur_sec * 0.95).max(dur_sec - 0.15).max(0.0),
        ];
        samples.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        samples.dedup_by(|a, b| (*a - *b).abs() < 0.05);

        let mut seen_onscreen: BTreeSet<String> = BTreeSet::new();
        let mut seen_visible_opacity: BTreeSet<String> = BTreeSet::new();
        let mut reported_text_clip: BTreeSet<String> = BTreeSet::new();
        let mut reported_text_overlap: BTreeSet<(String, String)> = BTreeSet::new();
        let mut reported_rig_gap: BTreeSet<(String, String)> = BTreeSet::new();

        let composite_groups: BTreeSet<&str> = scene
            .nodes
            .iter()
            .filter(|n| matches!(n.shape, Shape::Group {}) && n.composite)
            .map(|n| n.id.as_str())
            .collect();

        for &local_sec in &samples {
            let local_tick = local_sec * TICKS;
            let global_sec = ((scene.start as f64 + local_tick) / TICKS * 100.0).round() / 100.0;
            let Ok(poses) = scene.poses_with_fps(local_tick, movie.fps) else {
                continue;
            };
            let cam_state = scene
                .camera3d
                .as_ref()
                .map(|c| c.at(local_tick))
                .or_else(|| {
                    (poses.iter().any(Pose::has_3d)
                        || scene
                            .nodes
                            .iter()
                            .any(|n| matches!(n.shape, Shape::Mesh { .. })))
                    .then(|| aiv_ir::Camera3D::default().at(local_tick))
                });

            let mut boxes: Vec<Option<Box2D>> = Vec::with_capacity(scene.nodes.len());
            for (i, n) in scene.nodes.iter().enumerate() {
                let p = &poses[i];
                let active = n
                    .span
                    .as_ref()
                    .is_none_or(|s| local_tick >= s.start as f64 && local_tick < s.end as f64);
                if !active || mask_sources.contains(n.id.as_str()) {
                    boxes.push(None);
                    continue;
                }
                if p.opacity > 0.01 {
                    seen_visible_opacity.insert(n.id.clone());
                }
                let use_cam = cam_state.as_ref().filter(|_| {
                    scene.camera3d.is_some() || p.has_3d() || matches!(n.shape, Shape::Mesh { .. })
                });
                let b = node_world_box_projected(n, p, movie.size, use_cam);
                if let Some(ref bb) = b
                    && bb.intersects(&canvas_box)
                {
                    seen_onscreen.insert(n.id.clone());
                }
                boxes.push(b);
            }

            // 1. Check disconnected rig parts inside composite rig groups (catches floating heads/limbs!).
            for &gid in &composite_groups {
                let group_stepped = scene
                    .nodes
                    .iter()
                    .find(|n| n.id == gid)
                    .is_some_and(|n| n.step_frames.is_some());
                let children: Vec<(&Node, &Box2D)> = scene
                    .nodes
                    .iter()
                    .enumerate()
                    .filter(|(_, n)| {
                        n.parent.as_deref() == Some(gid)
                            && !matches!(n.shape, Shape::Group {})
                            && n.form.as_deref() != Some("light")
                    })
                    .filter_map(|(i, n)| boxes[i].as_ref().map(|b| (n, b)))
                    .collect();
                let has_pivot = children.iter().any(|(n, _)| n.pivot.is_some());
                if children.len() < 2 || (!group_stepped && !has_pivot) {
                    continue;
                }
                for (ci, (child, cbox)) in children.iter().enumerate() {
                    let min_gap = children
                        .iter()
                        .enumerate()
                        .filter(|&(oi, _)| oi != ci)
                        .map(|(_, (_, obox))| cbox.gap(obox))
                        .fold(f64::INFINITY, f64::min);
                    if min_gap > 14.0 && reported_rig_gap.insert((gid.to_owned(), child.id.clone()))
                    {
                        issues.push(LintIssue {
                            severity: "warning".into(),
                            code: "DISCONNECTED_RIG_PART".into(),
                            scene: scene.id.clone(),
                            object: Some(child.id.clone()),
                            time_sec: Some(global_sec),
                            message: format!(
                                "Child '{}' inside composite group '{}' is {:.1}px away from all sibling parts at {:.2}s.",
                                child.id, gid, min_gap, global_sec
                            ),
                            suggestion: "Remember `center` positions the `pivot` point in parent space; adjust `center` or `pivot` so rig joints overlap.".into(),
                        });
                    }
                }
            }

            // 2. Text safe-margin clipping and text-on-text overlap checks.
            let margin_x = cw * 0.015;
            let margin_y = ch * 0.015;
            let texts: Vec<(&Node, &Box2D)> = scene
                .nodes
                .iter()
                .enumerate()
                .filter(|(i, n)| matches!(n.shape, Shape::Text { .. }) && poses[*i].opacity > 0.1)
                .filter_map(|(i, n)| boxes[i].as_ref().map(|b| (n, b)))
                .collect();
            for (ti, (tnode, tbox)) in texts.iter().enumerate() {
                if (tbox.x < margin_x
                    || tbox.y < margin_y
                    || tbox.x + tbox.w > cw - margin_x
                    || tbox.y + tbox.h > ch - margin_y)
                    && reported_text_clip.insert(tnode.id.clone())
                {
                    issues.push(LintIssue {
                        severity: "warning".into(),
                        code: "TEXT_EDGE_CLIP".into(),
                        scene: scene.id.clone(),
                        object: Some(tnode.id.clone()),
                        time_sec: Some(global_sec),
                        message: format!(
                            "Text '{}' bounds [{:.0},{:.0} {:.0}x{:.0}] breach viewport safe margins ({}x{}).",
                            tnode.id, tbox.x, tbox.y, tbox.w, tbox.h, movie.size[0], movie.size[1]
                        ),
                        suggestion: "Reduce font size, shorten text, or move `center` inward away from frame edges.".into(),
                    });
                }
                for (onode, obox) in texts.iter().skip(ti + 1) {
                    if tbox.intersects(obox)
                        && reported_text_overlap.insert((tnode.id.clone(), onode.id.clone()))
                    {
                        issues.push(LintIssue {
                            severity: "warning".into(),
                            code: "TEXT_OVERLAP".into(),
                            scene: scene.id.clone(),
                            object: Some(tnode.id.clone()),
                            time_sec: Some(global_sec),
                            message: format!(
                                "Text '{}' overlaps text '{}' at {:.2}s.",
                                tnode.id, onode.id, global_sec
                            ),
                            suggestion: "Separate vertical `center` positions or stagger `start`/`end` spans.".into(),
                        });
                    }
                }
            }
        }

        // 3. Report layers that stayed completely offscreen or invisible across all samples.
        for n in &scene.nodes {
            if matches!(n.shape, Shape::Group {}) || mask_sources.contains(n.id.as_str()) {
                continue;
            }
            if !seen_visible_opacity.contains(&n.id) {
                // Only warn if layer span covers at least 20% of the scene (short intentional flashes ignored).
                let span_ticks = n
                    .span
                    .as_ref()
                    .map_or(dur_ticks, |s| s.end.saturating_sub(s.start));
                if span_ticks * 5 >= dur_ticks {
                    issues.push(LintIssue {
                        severity: "warning".into(),
                        code: "ZERO_OPACITY_LAYER".into(),
                        scene: scene.id.clone(),
                        object: Some(n.id.clone()),
                        time_sec: None,
                        message: format!(
                            "Layer '{}' stayed transparent across sampled timestamps.",
                            n.id
                        ),
                        suggestion: "Check `opacity`, `fade`, or `start`/`end` span.".into(),
                    });
                }
            } else if !seen_onscreen.contains(&n.id) {
                issues.push(LintIssue {
                    severity: "warning".into(),
                    code: "OFFSCREEN_LAYER".into(),
                    scene: scene.id.clone(),
                    object: Some(n.id.clone()),
                    time_sec: None,
                    message: format!(
                        "Layer '{}' remained completely outside the {}x{} viewport.",
                        n.id, movie.size[0], movie.size[1]
                    ),
                    suggestion:
                        "Move `center` inside canvas bounds or verify parent group coordinates."
                            .into(),
                });
            }
        }
    }

    // 4. Audio clipping / silence checks.
    if audio.has_audio {
        if audio.clipped_samples > 32 {
            issues.push(LintIssue {
                severity: "warning".into(),
                code: "AUDIO_CLIPPING".into(),
                scene: "_movie".into(),
                object: None,
                time_sec: None,
                message: format!(
                    "Mixed audio clipped on {} sampled points (peak {:.1} dBFS).",
                    audio.clipped_samples, audio.peak_dbfs
                ),
                suggestion: "Lower `gain` on loud clips or enable `compress` (e.g. 0.35) / `duck` on background tracks.".into(),
            });
        } else if audio.peak < 0.001 {
            issues.push(LintIssue {
                severity: "warning".into(),
                code: "AUDIO_SILENT".into(),
                scene: "_movie".into(),
                object: None,
                time_sec: None,
                message: "Audio tracks are declared but sampled mix is silent.".into(),
                suggestion: "Check clip `gain`, `start`/`end` timing, and WAV asset levels.".into(),
            });
        }
    }

    let errors = issues.iter().filter(|i| i.severity == "error").count();
    let warnings = issues.iter().filter(|i| i.severity == "warning").count();
    LintReport {
        ok: errors == 0 && warnings == 0,
        errors,
        warnings,
        duration_sec: (movie.duration as f64 / TICKS * 1000.0).round() / 1000.0,
        scenes: movie.scenes.len(),
        audio,
        issues,
    }
}
