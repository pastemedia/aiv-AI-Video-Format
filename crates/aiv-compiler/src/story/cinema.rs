//! High-level cinema authoring macros and tolerant LLM output extraction.
//!
//! All macros expand deterministically into standard RC56 AIV instructions so any
//! general-purpose AI model (Gemini, Claude, ChatGPT, or local LLMs) can direct
//! movie-grade 2D animation without hand-tuning low-level pixel/FX parameters.
use super::{Key, Layer, Story};
use aiv_ir::{CelShade, Fx, Glow, Grade, Outline, RimLight, Tint};
use anyhow::{Context, Result, bail, ensure};
use serde::Deserialize;

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RackFocus {
    pub from: String,
    pub to: String,
    pub at: f64,
    pub duration: Option<f64>,
    pub blur: Option<f64>,
}

/// Extract a storyboard JSON object (or plain Cast script) from general-purpose
/// LLM responses that may include markdown fences or conversational prose.
pub(super) fn extract_input(input: &str) -> Result<String> {
    let trimmed = input.trim();
    if trimmed.is_empty() || trimmed.starts_with('{') || super::directions::is_cast(trimmed) {
        return Ok(trimmed.to_owned());
    }
    // 1. Check fenced block at start or embedded inside prose (```json ... ``` or ``` ... ```).
    if let Some(fence_pos) = trimmed.find("```") {
        let after = &trimmed[fence_pos + 3..];
        let (tag, body) = after.split_once('\n').context("expected fenced JSON")?;
        let tag_clean = tag.trim();
        ensure!(
            matches!(tag_clean, "" | "json" | "JSON" | "cast" | "text"),
            "expected a JSON code block"
        );
        let close = body.find("```").context("missing closing fence")?;
        let inner = body[..close].trim();
        if !inner.is_empty() {
            return Ok(inner.to_owned());
        }
    }
    // 2. Fallback: extract the first balanced top-level JSON object {...} from prose.
    if let Some(obj) = extract_balanced_json(trimmed) {
        return Ok(obj.to_owned());
    }
    Ok(trimmed.to_owned())
}

fn extract_balanced_json(s: &str) -> Option<&str> {
    let start = s.find('{')?;
    let bytes = s.as_bytes();
    let mut depth = 0usize;
    let mut in_string = false;
    let mut escape = false;
    for (rel, &b) in bytes[start..].iter().enumerate() {
        if in_string {
            if escape {
                escape = false;
            } else if b == b'\\' {
                escape = true;
            } else if b == b'"' {
                in_string = false;
            }
            continue;
        }
        match b {
            b'"' => in_string = true,
            b'{' => depth += 1,
            b'}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(&s[start..=start + rel]);
                }
            }
            _ => {}
        }
    }
    None
}

pub fn style_grade(style: &str) -> Result<Grade> {
    let g = match style.trim().to_ascii_lowercase().as_str() {
        "ghibli" => Grade {
            filter: Some("ghibli".into()),
            exposure: 0.06,
            contrast: Some(1.05),
            saturation: Some(1.12),
            vignette: 0.22,
            grain: 0.05,
            bloom: 0.28,
            bloom_threshold: Some(0.62),
            bloom_radius: Some(18.0),
            temperature: 0.08,
            tint: 0.0,
        },
        "klaus" | "cinema" => Grade {
            filter: Some("cinema".into()),
            exposure: 0.05,
            contrast: Some(1.08),
            saturation: Some(1.10),
            vignette: 0.34,
            grain: 0.07,
            bloom: 0.36,
            bloom_threshold: Some(0.54),
            bloom_radius: Some(22.0),
            temperature: 0.12,
            tint: 0.0,
        },
        "moonlight" => Grade {
            filter: Some("moonlight".into()),
            exposure: 0.0,
            contrast: Some(1.08),
            saturation: Some(0.96),
            vignette: 0.38,
            grain: 0.07,
            bloom: 0.32,
            bloom_threshold: Some(0.55),
            bloom_radius: Some(20.0),
            temperature: -0.18,
            tint: 0.04,
        },
        "golden" => Grade {
            filter: Some("golden".into()),
            exposure: 0.08,
            contrast: Some(1.06),
            saturation: Some(1.14),
            vignette: 0.30,
            grain: 0.06,
            bloom: 0.40,
            bloom_threshold: Some(0.52),
            bloom_radius: Some(22.0),
            temperature: 0.22,
            tint: 0.02,
        },
        "anime" => Grade {
            filter: Some("anime".into()),
            exposure: 0.05,
            contrast: Some(1.12),
            saturation: Some(1.18),
            vignette: 0.18,
            grain: 0.03,
            bloom: 0.34,
            bloom_threshold: Some(0.58),
            bloom_radius: Some(16.0),
            temperature: 0.04,
            tint: 0.0,
        },
        "noir" => Grade {
            filter: Some("noir".into()),
            exposure: -0.05,
            contrast: Some(1.25),
            saturation: Some(0.15),
            vignette: 0.48,
            grain: 0.14,
            bloom: 0.22,
            bloom_threshold: Some(0.65),
            bloom_radius: Some(18.0),
            temperature: -0.05,
            tint: 0.0,
        },
        other => bail!(
            "unknown cinemaStyle '{other}'. Use ghibli, klaus, cinema, moonlight, golden, anime, or noir"
        ),
    };
    Ok(g)
}

pub fn lighting_fx(preset: &str) -> Result<Fx> {
    let fx = match preset.trim().to_ascii_lowercase().as_str() {
        "klaus-warm" => Fx {
            rim: Some(RimLight {
                angle: -25.0,
                width: 7.0,
                softness: 2.5,
                color: "#FFD982".into(),
                intensity: 1.35,
            }),
            shade: Some(CelShade {
                angle: -25.0,
                width: 16.0,
                softness: 5.0,
                color: "#1A214A".into(),
                opacity: 0.62,
            }),
            outline: Some(Outline {
                width: 1.8,
                color: "#171128".into(),
                opacity: 0.88,
            }),
            ..Fx::default()
        },
        "klaus-cool" => Fx {
            rim: Some(RimLight {
                angle: -150.0,
                width: 6.5,
                softness: 2.5,
                color: "#9CD4FF".into(),
                intensity: 1.25,
            }),
            shade: Some(CelShade {
                angle: -150.0,
                width: 16.0,
                softness: 5.0,
                color: "#111633".into(),
                opacity: 0.65,
            }),
            outline: Some(Outline {
                width: 1.8,
                color: "#101326".into(),
                opacity: 0.88,
            }),
            ..Fx::default()
        },
        "golden-rim" => Fx {
            rim: Some(RimLight {
                angle: -20.0,
                width: 8.0,
                softness: 3.0,
                color: "#FFE08C".into(),
                intensity: 1.45,
            }),
            shade: Some(CelShade {
                angle: -20.0,
                width: 14.0,
                softness: 5.0,
                color: "#3A2340".into(),
                opacity: 0.50,
            }),
            ..Fx::default()
        },
        "moonlight" => Fx {
            rim: Some(RimLight {
                angle: -35.0,
                width: 6.0,
                softness: 3.0,
                color: "#B8DCFF".into(),
                intensity: 1.2,
            }),
            tint: Some(Tint {
                color: "#22305A".into(),
                amount: 0.18,
            }),
            ..Fx::default()
        },
        "cel-ink" => Fx {
            shade: Some(CelShade {
                angle: -45.0,
                width: 14.0,
                softness: 2.0,
                color: "#222042".into(),
                opacity: 0.52,
            }),
            outline: Some(Outline {
                width: 2.2,
                color: "#141020".into(),
                opacity: 0.92,
            }),
            ..Fx::default()
        },
        "glow-warm" => Fx {
            glow: Some(Glow {
                radius: 22.0,
                intensity: 1.15,
                threshold: 0.28,
                color: Some("#FFBC5E".into()),
            }),
            ..Fx::default()
        },
        "glow-cool" => Fx {
            glow: Some(Glow {
                radius: 20.0,
                intensity: 1.1,
                threshold: 0.28,
                color: Some("#7CE8FF".into()),
            }),
            ..Fx::default()
        },
        other => bail!(
            "unknown lighting '{other}'. Use klaus-warm, klaus-cool, golden-rim, moonlight, cel-ink, glow-warm, or glow-cool"
        ),
    };
    Ok(fx)
}

fn upsert_blur_key(layer: &mut Layer, at: f64, blur: f64, ease: &str) -> Result<()> {
    if let Some(existing) = layer.keys.iter_mut().find(|k| (k.at - at).abs() < 0.0005) {
        ensure!(
            existing.blur.is_none(),
            "rackFocus conflicts with existing blur key at {at}s"
        );
        existing.blur = Some(blur);
        if existing.ease.is_none() {
            existing.ease = Some(ease.to_owned());
        }
    } else {
        layer.keys.push(Key {
            at,
            blur: Some(blur),
            ease: Some(ease.to_owned()),
            ..Key::default()
        });
        layer
            .keys
            .sort_by(|a, b| a.at.partial_cmp(&b.at).unwrap_or(std::cmp::Ordering::Equal));
    }
    Ok(())
}

pub(super) fn is_group_container(kind: &str) -> bool {
    matches!(kind, "group" | "component" | "rig" | "character" | "face")
}

fn prepare_layer(layer: &mut Layer, label: &str) -> Result<()> {
    if let Some(preset) = layer.lighting.take() {
        ensure!(
            layer.fx.is_none(),
            "{label} use lighting preset or explicit fx, not both"
        );
        layer.fx = Some(lighting_fx(&preset).with_context(|| format!("{label}.lighting"))?);
    }
    if is_group_container(&layer.kind)
        && (layer.fx.is_some()
            || layer.blur.is_some()
            || layer.keys.iter().any(|k| k.blur.is_some()))
    {
        layer.composite = true;
    }
    Ok(())
}

/// Expand high-level cinema macros (`cinemaStyle`, `lighting`, `rackFocus`) and
/// automatically enable `composite: true` on groups, components, rigs, and characters
/// using RC56 FX/lighting/blur.
pub(super) fn prepare(story: &mut Story) -> Result<()> {
    for (ci, comp) in story.components.iter_mut().enumerate() {
        for (li, layer) in comp.layers.iter_mut().enumerate() {
            prepare_layer(layer, &format!("components[{ci}].layers[{li}]"))?;
        }
    }

    for (si, scene) in story.scenes.iter_mut().enumerate() {
        if let Some(style) = scene.cinema_style.take() {
            ensure!(
                scene.grade.is_none(),
                "scenes[{si}] use cinemaStyle or grade, not both"
            );
            scene.grade =
                Some(style_grade(&style).with_context(|| format!("scenes[{si}].cinemaStyle"))?);
        }

        // Expand layer-level lighting presets & auto-composite on cinema containers.
        let layers = &mut scene.layers;
        {
            for (li, layer) in layers.iter_mut().enumerate() {
                prepare_layer(layer, &format!("scenes[{si}].layers[{li}]"))?;
            }

            // Expand scene-level rackFocus macro across two named layers.
            if let Some(rf) = scene.rack_focus.take() {
                ensure!(
                    rf.from != rf.to,
                    "scenes[{si}].rackFocus from and to must name different layers"
                );
                let dur = rf.duration.unwrap_or(1.0);
                let max_blur = rf.blur.unwrap_or(8.0);
                ensure!(
                    rf.at >= 0.0 && dur > 0.0 && rf.at + dur <= scene.duration + 1e-6,
                    "scenes[{si}].rackFocus timing [{}, {}] must fit scene duration {}",
                    rf.at,
                    rf.at + dur,
                    scene.duration
                );
                ensure!(
                    (0.5..=48.0).contains(&max_blur),
                    "scenes[{si}].rackFocus blur must be 0.5..=48"
                );
                let from_idx = layers
                    .iter()
                    .position(|l| l.id.as_deref() == Some(rf.from.as_str()))
                    .with_context(|| {
                        format!("scenes[{si}].rackFocus unknown layer '{}'", rf.from)
                    })?;
                let to_idx = layers
                    .iter()
                    .position(|l| l.id.as_deref() == Some(rf.to.as_str()))
                    .with_context(|| format!("scenes[{si}].rackFocus unknown layer '{}'", rf.to))?;
                for (idx, start_blur, end_blur) in
                    [(from_idx, 0.0, max_blur), (to_idx, max_blur, 0.0)]
                {
                    let layer = &mut layers[idx];
                    if is_group_container(&layer.kind) {
                        layer.composite = true;
                    }
                    let offset = layer.start.unwrap_or(0.0);
                    let layer_end = layer.end.unwrap_or(scene.duration).min(scene.duration);
                    let t0 = (rf.at - offset).max(0.0);
                    let t1 = (rf.at + dur - offset).min((layer_end - offset).max(0.0));
                    ensure!(
                        t1 > t0,
                        "scenes[{si}].rackFocus pull must fall inside target layer span"
                    );
                    layer.blur = Some(start_blur);
                    if t0 > 0.0005 {
                        upsert_blur_key(layer, t0, start_blur, "hold")?;
                    }
                    upsert_blur_key(layer, t1, end_blur, "ease-in-out")?;
                }
            }
        }
    }
    Ok(())
}
