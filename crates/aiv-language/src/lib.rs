use aiv_ir::*;
use anyhow::{Context, Result, bail, ensure};
use std::collections::BTreeMap;
const OBJECT_PROPERTIES: &[&str] = &[
    "center",
    "layer",
    "color",
    "radius",
    "size",
    "asset",
    "text",
    "font",
    "fontsize",
    "form",
    "gradient",
    "shadow",
    "typography",
    "mask",
    "clip",
    "blend",
    "rotation",
    "scale",
    "scalex",
    "scaley",
    "shearx",
    "sheary",
    "blur",
    "opacity",
    "span",
    "parent",
    "pivot",
    "step",
    "composite",
    "fx",
    "z",
    "rotx",
    "roty",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub severity: &'static str,
    pub code: &'static str,
    pub line: usize,
    pub column: usize,
    pub message: String,
    pub suggestion: Option<String>,
}

impl std::fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} line {} column {}: {}",
            self.code, self.line, self.column, self.message
        )?;
        if let Some(hint) = &self.suggestion {
            write!(f, " ({hint})")?;
        }
        Ok(())
    }
}

impl std::error::Error for Diagnostic {}

impl Diagnostic {
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "severity": self.severity,
            "code": self.code,
            "line": self.line,
            "column": self.column,
            "message": self.message,
            "suggestion": self.suggestion,
        })
    }
}

#[derive(Debug)]
pub struct ParseReport {
    pub movie: Movie,
    pub warnings: Vec<Diagnostic>,
}

fn diag_err(
    code: &'static str,
    line: usize,
    column: usize,
    message: impl Into<String>,
    suggestion: Option<String>,
) -> anyhow::Error {
    anyhow::Error::new(Diagnostic {
        severity: "error",
        code,
        line,
        column,
        message: message.into(),
        suggestion,
    })
}

fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut curr = vec![0; b.len() + 1];
    for (i, &ca) in a.iter().enumerate() {
        curr[0] = i + 1;
        for (j, &cb) in b.iter().enumerate() {
            let cost = usize::from(!ca.eq_ignore_ascii_case(&cb));
            curr[j + 1] = (prev[j + 1] + 1).min(curr[j] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[b.len()]
}

fn suggest<'a>(needle: &str, candidates: impl IntoIterator<Item = &'a str>) -> Option<String> {
    candidates
        .into_iter()
        .filter_map(|cand| {
            let d = edit_distance(needle, cand);
            (d > 0 && d <= 2).then_some((d, cand))
        })
        .min_by_key(|&(d, cand)| (d, cand))
        .map(|(_, cand)| format!("did you mean '{cand}'?"))
}

pub fn id(s: &str) -> Result<String> {
    ensure!(
        s.starts_with(|c: char| c.is_ascii_alphabetic())
            && s.bytes()
                .all(|x| x.is_ascii_alphanumeric() || b"_-".contains(&x)),
        "invalid identifier {s}"
    );
    Ok(s.into())
}

fn clean_with_col(line: &str) -> (&str, usize) {
    let (mut quote, mut escape) = (false, false);
    let mut end = line.len();
    for (i, c) in line.char_indices() {
        if escape {
            escape = false;
            continue;
        }
        if c == '\\' && quote {
            escape = true
        }
        if c == '"' {
            quote = !quote
        }
        if !quote && line[i..].starts_with("//") {
            end = i;
            break;
        }
    }
    let raw = &line[..end];
    let trimmed_start = raw.trim_start();
    let col = raw[..raw.len() - trimmed_start.len()].chars().count() + 1;
    (trimmed_start.trim_end(), col)
}

fn nth_word_col(line_text: &str, base_col: usize, nth: usize) -> usize {
    let mut in_word = false;
    let mut count = 0;
    for (i, ch) in line_text.char_indices() {
        if ch.is_whitespace() {
            in_word = false;
        } else if !in_word {
            if count == nth {
                return base_col + line_text[..i].chars().count();
            }
            count += 1;
            in_word = true;
        }
    }
    base_col
}

fn ticks_warn(s: &str) -> Result<(u64, bool)> {
    let s = s.to_ascii_lowercase();
    let (n, factor) = if let Some(n) = s.strip_suffix("ms") {
        (n, 48u128)
    } else {
        (s.strip_suffix('s').context("expected s or ms")?, 48000)
    };
    let (a, b) = n.split_once('.').unwrap_or((n, ""));
    ensure!(
        b.len() <= 18
            && a.len() <= 10
            && !a.is_empty()
            && a.bytes().chain(b.bytes()).all(|x| x.is_ascii_digit()),
        "invalid time"
    );
    let d = 10u128.pow(b.len() as u32);
    let v = format!("{a}{b}").parse::<u128>()? * factor;
    let (q, r) = (v / d, v % d);
    let out = (q + u128::from(2 * r > d || (2 * r == d && q % 2 == 1))).try_into()?;
    Ok((out, r != 0))
}

pub fn ticks(s: &str) -> Result<u64> {
    let (v, rounded) = ticks_warn(s)?;
    if rounded {
        eprintln!("AIV-W001 rounding {s} to nearest tick")
    }
    Ok(v)
}

fn parse_ticks(s: &str, line: usize, column: usize, warnings: &mut Vec<Diagnostic>) -> Result<u64> {
    let (v, rounded) = ticks_warn(s)?;
    if rounded {
        warnings.push(Diagnostic {
            severity: "warning",
            code: "AIV-W001",
            line,
            column,
            message: format!("rounding {s} to nearest tick"),
            suggestion: None,
        });
    }
    Ok(v)
}

fn color(s: &str) -> Result<u32> {
    ensure!(
        s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|x| x.is_ascii_hexdigit()),
        "expected #RRGGBB"
    );
    Ok(u32::from_str_radix(&s[1..], 16)?)
}
fn number(s: &str) -> Result<f64> {
    let n = s.trim().parse::<f64>()?;
    ensure!(
        n.abs() <= 100000. && !s.contains(['e', 'E']),
        "invalid number"
    );
    Ok(n)
}
fn pair(s: &str) -> Result<Point> {
    let (a, b) = s.split_once(',').context("expected x,y")?;
    Ok([number(a)?, number(b)?])
}

#[derive(Clone, Copy)]
struct FieldVal<'a> {
    value: &'a str,
    line: usize,
    key_col: usize,
    val_col: usize,
}

fn field_loc(s: &str, line: usize, base_col: usize) -> Result<(String, FieldVal<'_>)> {
    let (k, rest) = s.split_once(':').context("expected property")?;
    let trimmed_val = rest.trim_start();
    let val_offset = k.len() + 1 + (rest.len() - trimmed_val.len());
    let val_col = base_col + s[..val_offset].chars().count();
    Ok((
        k.trim().to_ascii_lowercase(),
        FieldVal {
            value: trimmed_val.trim_end(),
            line,
            key_col: base_col,
            val_col,
        },
    ))
}

type Fields<'a> = BTreeMap<String, FieldVal<'a>>;
fn add<'a>(p: &mut Fields<'a>, s: &'a str, line: usize, col: usize) -> Result<()> {
    let (k, v) = field_loc(s, line, col)?;
    ensure!(p.insert(k.clone(), v).is_none(), "duplicate {k}");
    Ok(())
}
fn get<'a>(p: &mut Fields<'a>, key: &str) -> Result<FieldVal<'a>> {
    p.remove(key).with_context(|| format!("missing {key}"))
}
fn size(p: &mut Fields) -> Result<Point> {
    let fv = get(p, "size")?;
    let v = pair(fv.value)
        .map_err(|e| diag_err("AIV-E001", fv.line, fv.val_col, format!("{e:#}"), None))?;
    if !v.iter().all(|x| *x > 0.) {
        return Err(diag_err(
            "AIV-E001",
            fv.line,
            fv.val_col,
            "invalid size",
            None,
        ));
    }
    Ok(v)
}
fn px(s: &str) -> Result<f64> {
    let s = s.to_ascii_lowercase();
    let n = number(s.strip_suffix("px").context("expected px")?)?;
    ensure!(n > 0., "positive dimension required");
    Ok(n)
}
fn scalar(name: &str, value: &str) -> Result<f64> {
    let n = number(value)?;
    match name {
        "scale" => {
            ensure!((0.001..=100.).contains(&n), "Scale must be 0.001 to 100")
        }
        "scale_x" | "scale_y" => {
            ensure!(
                (-100.0..=100.).contains(&n),
                "ScaleX/ScaleY must be -100 to 100"
            )
        }
        "shear_x" | "shear_y" => ensure!((-10.0..=10.0).contains(&n), "Shear must be -10 to 10"),
        "blur" => ensure!((0.0..=64.0).contains(&n), "Blur must be 0 to 64"),
        "opacity" => ensure!((0.0..=1.0).contains(&n), "Opacity must be 0 to 1"),
        "z" => ensure!(
            (-50000.0..=50000.0).contains(&n),
            "Z must be -50000 to 50000"
        ),
        "rotation" | "rot_x" | "rot_y" => (),
        _ => bail!("invalid track"),
    }
    Ok(n)
}

fn cam3d_scalar(name: &str, value: &str) -> Result<f64> {
    let n = number(value)?;
    match name {
        "fov" => ensure!(
            (10.0..=150.0).contains(&n),
            "Camera3D fov must be 10 to 150"
        ),
        "x" | "y" | "z" => ensure!(
            (-50000.0..=50000.0).contains(&n),
            "Camera3D position must be -50000 to 50000"
        ),
        "pitch" | "yaw" | "roll" => (),
        "dof_focus" => ensure!(
            (1.0..=100000.0).contains(&n),
            "Camera3D dof_focus must be 1 to 100000"
        ),
        "dof_strength" => ensure!(
            (0.0..=4.0).contains(&n),
            "Camera3D dof_strength must be 0 to 4"
        ),
        _ => bail!("unknown Camera3D track '{name}'"),
    }
    Ok(n)
}

fn parse_ease(token: &str) -> Result<(bool, Option<Ease>)> {
    let low = token.to_ascii_lowercase();
    match low.as_str() {
        "linear" => Ok((false, None)),
        "smooth" => Ok((true, None)),
        "hold" | "step" => Ok((false, Some(Ease::Hold))),
        "ease-in" => Ok((true, Some(Ease::EaseIn))),
        "ease-out" => Ok((true, Some(Ease::EaseOut))),
        "ease-in-out" => Ok((true, Some(Ease::EaseInOut))),
        "overshoot" => Ok((true, Some(Ease::Overshoot))),
        "bounce" => Ok((true, Some(Ease::Bounce))),
        _ => {
            if let Some(inner) = low
                .strip_prefix("bezier(")
                .and_then(|s| s.strip_suffix(')'))
            {
                let parts: Vec<_> = inner.split(',').collect();
                ensure!(parts.len() == 4, "bezier requires 4 numbers");
                let x1 = number(parts[0])?;
                let y1 = number(parts[1])?;
                let x2 = number(parts[2])?;
                let y2 = number(parts[3])?;
                ensure!(
                    (0.0..=1.0).contains(&x1)
                        && (0.0..=1.0).contains(&x2)
                        && (-3.0..=3.0).contains(&y1)
                        && (-3.0..=3.0).contains(&y2),
                    "bezier x must be 0..1 and y must be -3..3"
                );
                Ok((true, Some(Ease::Bezier { x1, y1, x2, y2 })))
            } else {
                bail!("unknown ease {token}")
            }
        }
    }
}

fn validate_fx(fx: &Fx) -> Result<()> {
    ensure!(
        fx.blur.is_finite() && (0.0..=64.0).contains(&fx.blur),
        "fx.blur must be 0 to 64"
    );
    if let Some(r) = &fx.rim {
        color(&r.color)?;
        ensure!(
            r.angle.is_finite()
                && r.angle.abs() <= 100000.0
                && (0.5..=64.0).contains(&r.width)
                && (0.0..=32.0).contains(&r.softness)
                && (0.0..=2.0).contains(&r.intensity),
            "invalid fx.rim parameters"
        );
    }
    if let Some(s) = &fx.shade {
        color(&s.color)?;
        ensure!(
            s.angle.is_finite()
                && s.angle.abs() <= 100000.0
                && (0.5..=96.0).contains(&s.width)
                && (0.0..=32.0).contains(&s.softness)
                && (0.0..=1.0).contains(&s.opacity),
            "invalid fx.shade parameters"
        );
    }
    if let Some(g) = &fx.glow {
        if let Some(c) = &g.color {
            color(c)?;
        }
        ensure!(
            (1.0..=64.0).contains(&g.radius)
                && (0.0..=3.0).contains(&g.intensity)
                && (0.0..=1.0).contains(&g.threshold),
            "invalid fx.glow parameters"
        );
    }
    if let Some(o) = &fx.outline {
        color(&o.color)?;
        ensure!(
            (0.5..=24.0).contains(&o.width) && (0.0..=1.0).contains(&o.opacity),
            "invalid fx.outline parameters"
        );
    }
    if let Some(t) = &fx.tint {
        color(&t.color)?;
        ensure!(
            (0.0..=1.0).contains(&t.amount),
            "invalid fx.tint parameters"
        );
    }
    Ok(())
}

struct ObjectMeta {
    parent_loc: Option<(usize, usize)>,
    mask_loc: Option<(usize, usize)>,
    span_loc: Option<(usize, usize)>,
}

fn object(
    line: usize,
    name: &str,
    k: &str,
    mut p: Fields,
    warnings: &mut Vec<Diagnostic>,
) -> Result<(Node, ObjectMeta)> {
    let center_fv = get(&mut p, "center")?;
    let center = pair(center_fv.value).map_err(|e| {
        diag_err(
            "AIV-E001",
            center_fv.line,
            center_fv.val_col,
            format!("{e:#}"),
            None,
        )
    })?;
    let layer = if let Some(fv) = p.remove("layer") {
        fv.value
            .parse()
            .map_err(|e| diag_err("AIV-E001", fv.line, fv.val_col, format!("{e}"), None))?
    } else {
        0
    };
    let color = if matches!(k, "image" | "mesh" | "group") {
        0
    } else {
        let fv = get(&mut p, "color")?;
        color(fv.value)
            .map_err(|e| diag_err("AIV-E001", fv.line, fv.val_col, format!("{e:#}"), None))?
    };
    let shape = match k {
        "group" => Shape::Group {},
        "circle" => {
            let fv = get(&mut p, "radius")?;
            Shape::Circle(
                px(fv.value).map_err(|e| {
                    diag_err("AIV-E001", fv.line, fv.val_col, format!("{e:#}"), None)
                })?,
            )
        }
        "rect" => Shape::Rect(size(&mut p)?),
        "image" => {
            let sz = size(&mut p)?;
            let fv = get(&mut p, "asset")?;
            Shape::Image {
                size: sz,
                asset: id(fv.value).map_err(|e| {
                    diag_err("AIV-E001", fv.line, fv.val_col, format!("{e:#}"), None)
                })?,
            }
        }
        "mesh" => {
            let sz = size(&mut p)?;
            let fv = get(&mut p, "asset")?;
            Shape::Mesh {
                size: sz,
                asset: id(fv.value).map_err(|e| {
                    diag_err("AIV-E001", fv.line, fv.val_col, format!("{e:#}"), None)
                })?,
            }
        }
        "text" => {
            let tfv = get(&mut p, "text")?;
            let value: String = serde_json::from_str(tfv.value)
                .map_err(|e| diag_err("AIV-E001", tfv.line, tfv.val_col, format!("{e}"), None))?;
            if value.len() > 4096 {
                return Err(diag_err(
                    "AIV-E001",
                    tfv.line,
                    tfv.val_col,
                    "text budget exceeded",
                    None,
                ));
            }
            let font = if let Some(font_fv) = p.remove("font") {
                let raw = font_fv.value.trim();
                if raw.starts_with('@') {
                    if !matches!(raw, "@Latin" | "@Bengali" | "@Devanagari" | "@MeeteiMayek") {
                        return Err(diag_err(
                            "AIV-E001",
                            font_fv.line,
                            font_fv.val_col,
                            "unsupported built-in font",
                            None,
                        ));
                    }
                    raw.to_owned()
                } else {
                    id(raw).map_err(|e| {
                        diag_err(
                            "AIV-E001",
                            font_fv.line,
                            font_fv.val_col,
                            format!("{e:#}"),
                            None,
                        )
                    })?
                }
            } else {
                format!("@{}", text_font(&value))
            };
            let ffv = get(&mut p, "fontsize")?;
            Shape::Text {
                value,
                size: px(ffv.value).map_err(|e| {
                    diag_err("AIV-E001", ffv.line, ffv.val_col, format!("{e:#}"), None)
                })?,
                font,
            }
        }
        _ => bail!("unknown shape {k}"),
    };
    let form = p
        .remove("form")
        .map(|fv| (fv.value.to_ascii_lowercase(), fv));
    if let Some((form, fv)) = &form
        && !((k == "rect"
            && matches!(
                form.as_str(),
                "rect" | "ellipse" | "pill" | "triangle" | "diamond" | "hexagon" | "star" | "light"
            ))
            || (k == "image"
                && matches!(
                    form.as_str(),
                    "rect" | "ellipse" | "pill" | "triangle" | "diamond" | "hexagon" | "star"
                )))
    {
        return Err(diag_err(
            "AIV-E001",
            fv.line,
            fv.val_col,
            "invalid Form for object kind",
            None,
        ));
    }
    let form = form.map(|(f, _)| f);
    let gradient = p
        .remove("gradient")
        .map(|fv| {
            crate::color(fv.value)
                .map_err(|e| diag_err("AIV-E001", fv.line, fv.val_col, format!("{e:#}"), None))
        })
        .transpose()?;
    ensure!(
        gradient.is_none() || !matches!(k, "image" | "mesh" | "group"),
        "Gradient cannot be used on images, meshes or groups"
    );
    let composite = if let Some(fv) = p.remove("composite") {
        let v = match fv.value.to_ascii_lowercase().as_str() {
            "true" => true,
            "false" => false,
            _ => {
                return Err(diag_err(
                    "AIV-E001",
                    fv.line,
                    fv.val_col,
                    "expected Composite: true or false",
                    None,
                ));
            }
        };
        if v && k != "group" {
            return Err(diag_err(
                "AIV-E001",
                fv.line,
                fv.val_col,
                "Composite requires a group object",
                None,
            ));
        }
        v
    } else {
        false
    };
    let painted_or_composite = k != "group" || composite;
    let shadow = if let Some(fv) = p.remove("shadow") {
        let s = compact_commas(fv.value);
        let args: Vec<_> = s.split_whitespace().collect();
        if !(args.len() == 4 && painted_or_composite) {
            return Err(diag_err(
                "AIV-E001",
                fv.line,
                fv.val_col,
                "expected Shadow: dx,dy blur color opacity on a visible shape or composite group",
                None,
            ));
        }
        let blur = number(args[1])
            .map_err(|e| diag_err("AIV-E001", fv.line, fv.val_col, format!("{e:#}"), None))?;
        if !(0.0..=64.).contains(&blur) {
            return Err(diag_err(
                "AIV-E001",
                fv.line,
                fv.val_col,
                "shadow blur must be 0 to 64",
                None,
            ));
        }
        Some(Shadow {
            offset: pair(args[0])
                .map_err(|e| diag_err("AIV-E001", fv.line, fv.val_col, format!("{e:#}"), None))?,
            blur,
            color: crate::color(args[2])
                .map_err(|e| diag_err("AIV-E001", fv.line, fv.val_col, format!("{e:#}"), None))?,
            opacity: scalar("opacity", args[3])
                .map_err(|e| diag_err("AIV-E001", fv.line, fv.val_col, format!("{e:#}"), None))?,
        })
    } else {
        None
    };
    ensure!(
        form.as_deref() != Some("light") || (shadow.is_none() && gradient.is_none()),
        "light cannot take a shadow or gradient"
    );
    let typography = if let Some(fv) = p.remove("typography") {
        let v: Typography = serde_json::from_str(fv.value)
            .map_err(|e| diag_err("AIV-E001", fv.line, fv.val_col, format!("{e}"), None))?;
        if !(k == "text"
            && v.tracking.abs() <= 500.
            && (0.5..=4.).contains(&v.leading.unwrap_or(1.15))
            && matches!(v.align.as_deref(), None | Some("left" | "center" | "right")))
        {
            return Err(diag_err(
                "AIV-E001",
                fv.line,
                fv.val_col,
                "invalid typography or non-text layer",
                None,
            ));
        }
        if !(matches!(
            v.reveal.as_deref(),
            None | Some("typewriter" | "rise" | "wave")
        ) && v
            .seconds
            .is_none_or(|t| v.reveal.is_some() && (0.001..=86400.).contains(&t)))
        {
            return Err(diag_err(
                "AIV-E001",
                fv.line,
                fv.val_col,
                "invalid text reveal or seconds",
                None,
            ));
        }
        Some(v)
    } else {
        None
    };
    if let Shape::Text { value, .. } = &shape {
        ensure!(
            !value.contains('\r')
                && (!value.contains('\n')
                    || (typography.is_some() && value.split('\n').count() <= 32)),
            "multiline text requires typography and up to 32 lines"
        );
    }
    let (mask, mask_loc) = if let Some(fv) = p.remove("mask") {
        let m = id(fv.value)
            .map_err(|e| diag_err("AIV-E001", fv.line, fv.val_col, format!("{e:#}"), None))?;
        (Some(m), Some((fv.line, fv.val_col)))
    } else {
        (None, None)
    };
    let clip = if let Some(fv) = p.remove("clip") {
        let v: [f64; 4] = serde_json::from_str(fv.value)
            .map_err(|e| diag_err("AIV-E001", fv.line, fv.val_col, format!("{e}"), None))?;
        if !(v.iter().all(|x| x.abs() <= 100000.) && v[2] > 0. && v[3] > 0.) {
            return Err(diag_err(
                "AIV-E001",
                fv.line,
                fv.val_col,
                "clip needs [x,y,positive width,positive height]",
                None,
            ));
        }
        Some(v)
    } else {
        None
    };
    let blend = if let Some(fv) = p.remove("blend") {
        let b = fv.value.to_ascii_lowercase();
        if !matches!(
            b.as_str(),
            "normal"
                | "multiply"
                | "screen"
                | "overlay"
                | "add"
                | "difference"
                | "soft-light"
                | "hard-light"
                | "darken"
                | "lighten"
                | "color-dodge"
        ) {
            return Err(diag_err(
                "AIV-E001",
                fv.line,
                fv.val_col,
                "unknown blend mode",
                suggest(
                    &b,
                    [
                        "normal",
                        "multiply",
                        "screen",
                        "overlay",
                        "add",
                        "difference",
                        "soft-light",
                        "hard-light",
                        "darken",
                        "lighten",
                        "color-dodge",
                    ],
                ),
            ));
        }
        Some(b)
    } else {
        None
    };
    let fx = if let Some(fv) = p.remove("fx") {
        let parsed: Fx = serde_json::from_str(fv.value)
            .map_err(|e| diag_err("AIV-E001", fv.line, fv.val_col, format!("{e}"), None))?;
        validate_fx(&parsed)
            .map_err(|e| diag_err("AIV-E001", fv.line, fv.val_col, format!("{e:#}"), None))?;
        (!parsed.is_empty()).then_some(parsed)
    } else {
        None
    };
    ensure!(
        (mask.is_none() && clip.is_none() && blend.is_none() && fx.is_none())
            || (painted_or_composite && form.as_deref() != Some("light")),
        "compositing requires painted artwork or a composite group"
    );
    let mut tracks = BTreeMap::new();
    for (prop_key, track_key) in [
        ("rotation", "rotation"),
        ("scale", "scale"),
        ("scalex", "scale_x"),
        ("scaley", "scale_y"),
        ("shearx", "shear_x"),
        ("sheary", "shear_y"),
        ("blur", "blur"),
        ("opacity", "opacity"),
        ("z", "z"),
        ("rotx", "rot_x"),
        ("roty", "rot_y"),
    ] {
        if let Some(fv) = p.remove(prop_key) {
            if track_key == "blur" && (!painted_or_composite || form.as_deref() == Some("light")) {
                return Err(diag_err(
                    "AIV-E001",
                    fv.line,
                    fv.val_col,
                    "Blur requires painted artwork or a composite group",
                    None,
                ));
            }
            tracks.insert(
                track_key.into(),
                Track {
                    initial: scalar(track_key, fv.value).map_err(|e| {
                        diag_err("AIV-E001", fv.line, fv.val_col, format!("{e:#}"), None)
                    })?,
                    keys: vec![],
                },
            );
        }
    }
    let step_frames = if let Some(fv) = p.remove("step") {
        let step: u32 = fv
            .value
            .parse()
            .map_err(|e| diag_err("AIV-E001", fv.line, fv.val_col, format!("{e}"), None))?;
        if !(1..=24).contains(&step) {
            return Err(diag_err(
                "AIV-E001",
                fv.line,
                fv.val_col,
                "Step must be 1 to 24 frames",
                None,
            ));
        }
        (step > 1).then_some(step)
    } else {
        None
    };
    let (span, span_loc) = if let Some(fv) = p.remove("span") {
        let v: Vec<_> = fv.value.split_whitespace().collect();
        if !matches!(v.len(), 2 | 3) {
            return Err(diag_err(
                "AIV-E001",
                fv.line,
                fv.val_col,
                "expected Span: start end [offset]",
                None,
            ));
        }
        let start = parse_ticks(v[0], fv.line, fv.val_col, warnings)
            .map_err(|e| diag_err("AIV-E001", fv.line, fv.val_col, format!("{e:#}"), None))?;
        let end = parse_ticks(v[1], fv.line, fv.val_col, warnings)
            .map_err(|e| diag_err("AIV-E001", fv.line, fv.val_col, format!("{e:#}"), None))?;
        let offset = parse_ticks(v.get(2).unwrap_or(&"0s"), fv.line, fv.val_col, warnings)
            .map_err(|e| diag_err("AIV-E001", fv.line, fv.val_col, format!("{e:#}"), None))?;
        if start >= end {
            return Err(diag_err(
                "AIV-E001",
                fv.line,
                fv.val_col,
                "empty span",
                None,
            ));
        }
        (
            Some(Span { start, end, offset }),
            Some((fv.line, fv.val_col)),
        )
    } else {
        (None, None)
    };
    let (parent, parent_loc) = if let Some(fv) = p.remove("parent") {
        let par = id(fv.value)
            .map_err(|e| diag_err("AIV-E001", fv.line, fv.val_col, format!("{e:#}"), None))?;
        (Some(par), Some((fv.line, fv.val_col)))
    } else {
        (None, None)
    };
    let pivot = p
        .remove("pivot")
        .map(|fv| {
            pair(fv.value)
                .map_err(|e| diag_err("AIV-E001", fv.line, fv.val_col, format!("{e:#}"), None))
        })
        .transpose()?;
    ensure!(
        pivot.is_none() || k != "group",
        "group origin already defines its joint"
    );
    if let Some((unexpected, fv)) = p.into_iter().next() {
        return Err(diag_err(
            "AIV-E001",
            fv.line,
            fv.key_col,
            format!("unexpected property {unexpected}"),
            suggest(&unexpected, OBJECT_PROPERTIES.iter().copied()),
        ));
    }
    Ok((
        Node {
            id: id(name)?,
            line,
            center,
            color,
            layer,
            shape,
            typography,
            mask,
            clip,
            blend,
            shadow,
            parent,
            pivot,
            form,
            gradient,
            span,
            step_frames,
            composite,
            fx,
            moves: vec![],
            tracks,
        },
        ObjectMeta {
            parent_loc,
            mask_loc,
            span_loc,
        },
    ))
}
fn kw(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}
fn compact_commas(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for part in s.split(',') {
        if !out.is_empty() {
            out.push(',');
        }
        out.push_str(part.trim_matches([' ', '\t']));
    }
    out
}
fn motion(
    s: &str,
    line: usize,
    base_col: usize,
    warnings: &mut Vec<Diagnostic>,
) -> Result<(String, usize, Motion)> {
    let target_col = nth_word_col(s, base_col, 1);
    let s = compact_commas(s);
    let v: Vec<_> = s.split_whitespace().collect();
    ensure!(
        v.len() == 12
            && kw(v[2], "from")
            && kw(v[4], "to")
            && kw(v[6], "from")
            && kw(v[8], "to")
            && kw(v[10], "ease"),
        "bad Move"
    );
    let (smooth, ease) = parse_ease(v[11])?;
    Ok((
        id(v[1])?,
        target_col,
        Motion {
            from: pair(v[3])?,
            to: pair(v[5])?,
            start: parse_ticks(v[7], line, base_col, warnings)?,
            end: parse_ticks(v[9], line, base_col, warnings)?,
            smooth,
            ease,
        },
    ))
}

pub fn parse(src: &str) -> Result<Movie> {
    match parse_with_diagnostics(src) {
        Ok(report) => Ok(report.movie),
        Err(diag) => Err(anyhow::Error::new(diag)),
    }
}

pub fn parse_with_diagnostics(src: &str) -> std::result::Result<ParseReport, Diagnostic> {
    if src.len() > 16 * 1024 * 1024 {
        return Err(Diagnostic {
            severity: "error",
            code: "AIV-E001",
            line: 1,
            column: 1,
            message: "source budget exceeded".into(),
            suggestion: None,
        });
    }
    let mut line = 1usize;
    let mut col = 1usize;
    let mut warnings = Vec::new();
    let mut lines = src
        .lines()
        .enumerate()
        .filter_map(|(i, l)| {
            let (s, c) = clean_with_col(l);
            (!s.is_empty()).then_some((i + 1, c, s))
        })
        .peekable();
    let result = (|| -> Result<Movie> {
        let (i, c, first) = lines.next().context("empty source")?;
        line = i;
        col = c;
        let header_tokens: Vec<_> = first.split_whitespace().collect();
        ensure!(
            header_tokens.len() == 2 && kw(header_tokens[0], "AIV") && header_tokens[1] == "1.0",
            "expected AIV 1.0"
        );
        let mut h = Fields::new();
        while let Some((i, c, s)) = lines.next_if(|(_, _, s)| {
            s.contains(':')
                && !s
                    .split_whitespace()
                    .next()
                    .is_some_and(|w| kw(w, "clip") || kw(w, "scene"))
        }) {
            line = i;
            col = c;
            add(&mut h, s, i, c)?;
        }
        let title_fv = get(&mut h, "title")?;
        line = title_fv.line;
        col = title_fv.val_col;
        let title: String = serde_json::from_str(title_fv.value)?;
        ensure!(title.len() <= 4096, "title budget exceeded");
        let size_fv = get(&mut h, "size")?;
        line = size_fv.line;
        col = size_fv.val_col;
        let (w, hgt) = size_fv
            .value
            .split_once(['x', 'X'])
            .context("expected WxH")?;
        let size = [w.trim().parse()?, hgt.trim().parse()?];
        ensure!(
            size.iter().all(|n| (1..=8192).contains(n)) && size[0] * size[1] <= 16777216,
            "canvas budget exceeded"
        );
        let fps_fv = get(&mut h, "fps")?;
        line = fps_fv.line;
        col = fps_fv.val_col;
        let rate = fps_fv.value;
        let (a, b) = rate.split_once('/').unwrap_or((rate, "1"));
        let fps: [u32; 2] = [a.parse()?, b.parse()?];
        ensure!(
            fps[1] > 0 && fps[1] <= 100000 && fps[0] >= fps[1] && fps[0] <= 240 * fps[1],
            "bad FPS"
        );
        let dur_fv = get(&mut h, "duration")?;
        line = dur_fv.line;
        col = dur_fv.val_col;
        let duration = parse_ticks(dur_fv.value, dur_fv.line, dur_fv.val_col, &mut warnings)?;
        ensure!(
            duration > 0 && duration <= 48000 * 86400 && h.is_empty(),
            "bad duration or header"
        );
        let mut scenes = vec![];
        let mut movie_audio = vec![];
        let mut last = 0;
        let mut ids = std::collections::HashSet::new();
        while let Some((i, c, s)) = lines.next() {
            line = i;
            col = c;
            let v: Vec<_> = s.split_whitespace().collect();
            if kw(v[0], "clip") {
                ensure!(movie_audio.len() < 64, "audio clip budget exceeded");
                movie_audio.push(clip(&v, duration, i, c, &mut warnings)?);
                continue;
            }
            ensure!(
                v.len() == 6 && kw(v[0], "scene") && kw(v[2], "from") && kw(v[4], "to"),
                "expected Scene"
            );
            let (start, end) = (
                parse_ticks(v[3], i, nth_word_col(s, c, 3), &mut warnings)?,
                parse_ticks(v[5], i, nth_word_col(s, c, 5), &mut warnings)?,
            );
            ensure!(
                start >= last && end > start && end <= duration && ids.insert(v[1]),
                "overlap, duplicate ID or invalid scene range"
            );
            let contiguous = !scenes.is_empty() && start == last;
            last = end;
            let mut sc = Scene {
                id: id(v[1])?,
                start,
                end,
                background: 0,
                grade: None,
                camera3d: None,
                transition: None,
                nodes: vec![],
                notes: vec![],
                audio: vec![],
            };
            let mut bg = false;
            let mut moves = vec![];
            let mut tracks = vec![];
            let mut cam3d_tracks: Vec<(usize, usize, String, Key)> = vec![];
            let mut names = BTreeMap::new();
            let mut metas = Vec::new();
            loop {
                let (i, c, s) = lines.next().context("missing scene End")?;
                line = i;
                col = c;
                if kw(s, "end") {
                    break;
                }
                let words: Vec<_> = s.split_whitespace().collect();
                if kw(words[0], "clip") {
                    ensure!(sc.audio.len() < 32, "audio clip budget exceeded");
                    sc.audio
                        .push(clip(&words, end - start, i, c, &mut warnings)?);
                } else if kw(words[0], "object") {
                    ensure!(
                        words.len() == 3
                            && sc.nodes.len() < 10000
                            && names.insert(words[1], sc.nodes.len()).is_none(),
                        "invalid or duplicate object"
                    );
                    let mut p = Fields::new();
                    loop {
                        let (j, jc, t) = lines.next().context("missing object End")?;
                        line = j;
                        col = jc;
                        if kw(t, "end") {
                            break;
                        }
                        add(&mut p, t, j, jc)?;
                    }
                    line = i;
                    col = c;
                    let (node, meta) = object(
                        i,
                        words[1],
                        &words[2].to_ascii_lowercase(),
                        p,
                        &mut warnings,
                    )?;
                    sc.nodes.push(node);
                    metas.push(meta);
                } else if kw(words[0], "cam3d") {
                    let compact = compact_commas(s);
                    let cw: Vec<_> = compact.split_whitespace().collect();
                    ensure!(
                        cw.len() == 12
                            && kw(cw[2], "from")
                            && kw(cw[4], "to")
                            && kw(cw[6], "from")
                            && kw(cw[8], "to")
                            && kw(cw[10], "ease"),
                        "invalid Cam3D animation"
                    );
                    let (smooth, ease) = parse_ease(cw[11])?;
                    let prop = cw[1].to_ascii_lowercase();
                    cam3d_tracks.push((
                        i,
                        nth_word_col(s, c, 1),
                        prop.clone(),
                        Key {
                            start: parse_ticks(cw[7], i, nth_word_col(s, c, 7), &mut warnings)?,
                            end: parse_ticks(cw[9], i, nth_word_col(s, c, 9), &mut warnings)?,
                            from: cam3d_scalar(&prop, cw[3])?,
                            to: cam3d_scalar(&prop, cw[5])?,
                            smooth,
                            ease,
                        },
                    ));
                } else if [
                    "rotate", "scale", "scalex", "scaley", "shearx", "sheary", "blur", "opacity",
                    "z", "rotx", "roty",
                ]
                .iter()
                .any(|k| kw(words[0], k))
                {
                    let compact = compact_commas(s);
                    let cw: Vec<_> = compact.split_whitespace().collect();
                    ensure!(
                        cw.len() == 12
                            && kw(cw[2], "from")
                            && kw(cw[4], "to")
                            && kw(cw[6], "from")
                            && kw(cw[8], "to")
                            && kw(cw[10], "ease"),
                        "invalid animation"
                    );
                    let (smooth, ease) = parse_ease(cw[11])?;
                    let prop = match cw[0].to_ascii_lowercase().as_str() {
                        "rotate" => "rotation",
                        "scale" => "scale",
                        "scalex" => "scale_x",
                        "scaley" => "scale_y",
                        "shearx" => "shear_x",
                        "sheary" => "shear_y",
                        "blur" => "blur",
                        "z" => "z",
                        "rotx" => "rot_x",
                        "roty" => "rot_y",
                        _ => "opacity",
                    };
                    tracks.push((
                        i,
                        nth_word_col(s, c, 1),
                        words[1],
                        prop,
                        Key {
                            start: parse_ticks(cw[7], i, nth_word_col(s, c, 7), &mut warnings)?,
                            end: parse_ticks(cw[9], i, nth_word_col(s, c, 9), &mut warnings)?,
                            from: scalar(prop, cw[3])?,
                            to: scalar(prop, cw[5])?,
                            smooth,
                            ease,
                        },
                    ));
                } else if kw(words[0], "move") {
                    moves.push((i, motion(s, i, c, &mut warnings)?))
                } else {
                    let (k, fv) = field_loc(s, i, c)?;
                    let val = fv.value;
                    col = fv.val_col;
                    match k.as_str() {
                        "transition" if contiguous && sc.transition.is_none() => {
                            let args: Vec<_> = val.split_whitespace().collect();
                            ensure!(args.len() == 2, "expected transition and duration");
                            let kind = args[0].to_ascii_lowercase();
                            let duration = parse_ticks(args[1], i, fv.val_col, &mut warnings)?;
                            ensure!(
                                matches!(
                                    kind.as_str(),
                                    "dissolve" | "wipe" | "slide" | "iris" | "blinds" | "fade"
                                ) && duration > 0
                                    && duration <= end - start,
                                "invalid transition"
                            );
                            sc.transition = Some(Transition { kind, duration });
                        }
                        "camera3d" if sc.camera3d.is_none() => {
                            let cam: Camera3D = serde_json::from_str(val)?;
                            ensure!(
                                cam.tracks.is_empty()
                                    && (10.0..=150.0).contains(&cam.fov)
                                    && cam.x.is_finite()
                                    && cam.x.abs() <= 50000.0
                                    && cam.y.is_finite()
                                    && cam.y.abs() <= 50000.0
                                    && cam.z.is_finite()
                                    && cam.z.abs() <= 50000.0
                                    && cam.pitch.is_finite()
                                    && cam.yaw.is_finite()
                                    && cam.roll.is_finite()
                                    && cam.dof_focus.is_none_or(
                                        |d| d.is_finite() && (1.0..=100000.0).contains(&d)
                                    )
                                    && (0.0..=4.0).contains(&cam.dof_strength),
                                "invalid Camera3D parameters"
                            );
                            sc.camera3d = Some(cam);
                        }
                        "grade" if sc.grade.is_none() => {
                            let g: Grade = serde_json::from_str(val)?;
                            ensure!(
                                matches!(
                                    g.filter.as_deref(),
                                    None | Some(
                                        "noir"
                                            | "sunset"
                                            | "teal"
                                            | "vintage"
                                            | "ghibli"
                                            | "cinema"
                                            | "moonlight"
                                            | "golden"
                                            | "anime"
                                    )
                                ) && g.exposure.abs() <= 3.
                                    && (0.0..=3.).contains(&g.saturation.unwrap_or(1.))
                                    && (0.0..=3.).contains(&g.contrast.unwrap_or(1.))
                                    && (0.0..=1.).contains(&g.vignette)
                                    && (0.0..=1.).contains(&g.grain)
                                    && (0.0..=1.).contains(&g.bloom)
                                    && (0.0..=1.).contains(&g.bloom_threshold.unwrap_or(0.65))
                                    && (1.0..=64.).contains(&g.bloom_radius.unwrap_or(16.))
                                    && (-1.0..=1.).contains(&g.temperature)
                                    && (-1.0..=1.).contains(&g.tint),
                                "invalid grade values or filter"
                            );
                            sc.grade = Some(g);
                        }
                        "background" if !bg => {
                            sc.background = color(val)?;
                            bg = true
                        }
                        "describe" => {
                            let note: String = serde_json::from_str(val)?;
                            ensure!(note.len() <= 65536, "describe budget exceeded");
                            sc.notes.push(note);
                        }
                        _ => {
                            col = fv.key_col;
                            bail!("unexpected {k}")
                        }
                    }
                }
            }
            for (i, target_col, prop, k) in cam3d_tracks {
                line = i;
                col = target_col;
                let cam = sc.camera3d.get_or_insert_with(Camera3D::default);
                let default_init = match prop.as_str() {
                    "fov" => cam.fov,
                    "x" => cam.x,
                    "y" => cam.y,
                    "z" => cam.z,
                    "pitch" => cam.pitch,
                    "yaw" => cam.yaw,
                    "roll" => cam.roll,
                    "dof_focus" => cam.dof_focus.unwrap_or(k.from),
                    "dof_strength" => cam.dof_strength,
                    _ => bail!("unknown Camera3D track '{prop}'"),
                };
                let track = cam.tracks.entry(prop.clone()).or_insert_with(|| Track {
                    initial: default_init,
                    keys: vec![],
                });
                let (last, pos) = track
                    .keys
                    .last()
                    .map_or((0, track.initial), |key| (key.end, key.to));
                ensure!(
                    last <= k.start && k.end > k.start && k.end <= end - start && pos == k.from,
                    "overlap, discontinuity or out of range Cam3D {prop}"
                );
                track.keys.push(k);
            }
            for (i, (target, target_col, m)) in moves {
                line = i;
                col = target_col;
                let Some(&idx) = names.get(target.as_str()) else {
                    return Err(diag_err(
                        "AIV-E021",
                        i,
                        target_col,
                        format!("unknown object {target}"),
                        suggest(&target, names.keys().copied()),
                    ));
                };
                let node = &mut sc.nodes[idx];
                let (prev, pos) = node
                    .moves
                    .last()
                    .map_or((0, node.center), |m| (m.end, m.to));
                ensure!(
                    m.start >= prev && m.end > m.start && m.end <= end - start && pos == m.from,
                    "overlap, discontinuity or out of range Move"
                );
                node.moves.push(m);
            }
            for (i, target_col, target, prop, k) in tracks {
                line = i;
                col = target_col;
                let Some(&idx) = names.get(target) else {
                    return Err(diag_err(
                        "AIV-E021",
                        i,
                        target_col,
                        format!("unknown object {target}"),
                        suggest(target, names.keys().copied()),
                    ));
                };
                if prop == "blur" {
                    let target_node = &sc.nodes[idx];
                    ensure!(
                        (!matches!(target_node.shape, Shape::Group {}) || target_node.composite)
                            && target_node.form.as_deref() != Some("light"),
                        "Blur requires painted artwork or a composite group"
                    );
                }
                let default_init = match prop {
                    "rotation" | "shear_x" | "shear_y" | "blur" | "z" | "rot_x" | "rot_y" => 0.,
                    _ => 1.,
                };
                let track = sc.nodes[idx]
                    .tracks
                    .entry(prop.into())
                    .or_insert_with(|| Track {
                        initial: default_init,
                        keys: vec![],
                    });
                let (last, pos) = track
                    .keys
                    .last()
                    .map_or((0, track.initial), |key| (key.end, key.to));
                ensure!(
                    last <= k.start && k.end > k.start && k.end <= end - start && pos == k.from,
                    "overlap, discontinuity or out of range {prop}"
                );
                track.keys.push(k);
            }
            for (node_idx, (node, meta)) in sc.nodes.iter().zip(&metas).enumerate() {
                line = node.line;
                col = 1;
                if let Some(span) = &node.span
                    && span.end > end - start
                {
                    let (sl, sc_col) = meta.span_loc.unwrap_or((node.line, 1));
                    return Err(diag_err("AIV-E001", sl, sc_col, "span exceeds scene", None));
                }
                if let Some(mask) = &node.mask {
                    let (ml, mc) = meta.mask_loc.unwrap_or((node.line, 1));
                    let Some(&idx) = names.get(mask.as_str()) else {
                        return Err(diag_err(
                            "AIV-E021",
                            ml,
                            mc,
                            format!("unknown mask {mask}"),
                            suggest(mask, names.keys().copied()),
                        ));
                    };
                    let target = &sc.nodes[idx];
                    line = ml;
                    col = mc;
                    ensure!(
                        idx != node_idx
                            && target.mask.is_none()
                            && target.blend.is_none()
                            && target.shadow.is_none()
                            && target.form.as_deref() != Some("light")
                            && (!matches!(target.shape, Shape::Group {}) || target.composite),
                        "mask source must be plain artwork or composite group without shadow, blend or another mask"
                    );
                }
                if let Some(seconds) = node.typography.as_ref().and_then(|v| v.seconds) {
                    line = node.line;
                    col = 1;
                    ensure!(
                        seconds * 48000.
                            <= node.span.as_ref().map_or(end - start, |s| s.end - s.start) as f64
                                + 1e-6,
                        "text reveal exceeds layer"
                    );
                }
                let mut cur_idx = node_idx;
                let mut depth = 0;
                let mut composite_depth = usize::from(node.composite);
                while let Some(id) = sc.nodes[cur_idx].parent.as_deref() {
                    let (pl, pc) = metas[cur_idx]
                        .parent_loc
                        .unwrap_or((sc.nodes[cur_idx].line, 1));
                    line = pl;
                    col = pc;
                    ensure!(id != node.id, "parent cycle at {}", node.id);
                    depth += 1;
                    ensure!(depth <= 24, "parent cycle or hierarchy deeper than 24");
                    let Some(&idx) = names.get(id) else {
                        return Err(diag_err(
                            "AIV-E021",
                            pl,
                            pc,
                            format!("unknown parent {id}"),
                            suggest(id, names.keys().copied()),
                        ));
                    };
                    if sc.nodes[idx].composite {
                        composite_depth += 1;
                        ensure!(
                            composite_depth <= 8,
                            "composite group nesting deeper than 8"
                        );
                    }
                    cur_idx = idx;
                }
                // Reject a node referencing an ancestor composite group as its own mask.
                if let Some(mask) = &node.mask {
                    let mut anc = node_idx;
                    while let Some(pid) = sc.nodes[anc].parent.as_deref() {
                        if pid == mask {
                            let (ml, mc) = meta.mask_loc.unwrap_or((node.line, 1));
                            return Err(diag_err(
                                "AIV-E001",
                                ml,
                                mc,
                                "node cannot be masked by its own ancestor",
                                None,
                            ));
                        }
                        anc = names[pid];
                    }
                }
            }
            sc.nodes.sort_by_key(|n| n.layer);
            scenes.push(sc);
        }
        ensure!(!scenes.is_empty(), "missing scene");
        Ok(Movie {
            title,
            size,
            fps,
            duration,
            scenes,
            audio: movie_audio,
        })
    })();
    match result {
        Ok(movie) => Ok(ParseReport { movie, warnings }),
        Err(err) => {
            if let Some(diag) = err.downcast_ref::<Diagnostic>() {
                Err(diag.clone())
            } else {
                Err(Diagnostic {
                    severity: "error",
                    code: "AIV-E001",
                    line,
                    column: col,
                    message: format!("{err:#}"),
                    suggestion: None,
                })
            }
        }
    }
}

fn clip(
    words: &[&str],
    duration: u64,
    line: usize,
    col: usize,
    warnings: &mut Vec<Diagnostic>,
) -> Result<Clip> {
    ensure!(
        words.len() >= 6 && kw(words[2], "from") && kw(words[4], "to"),
        "expected Clip asset from start to end"
    );
    let start = parse_ticks(words[3], line, col, warnings)?;
    let end = parse_ticks(words[5], line, col, warnings)?;
    ensure!(start < end && end <= duration, "clip outside scene");
    let mut rest = &words[6..];
    let mut offset = None;
    if let [k, v, tail @ ..] = rest
        && kw(k, "offset")
    {
        offset = Some(parse_ticks(v, line, col, warnings)?);
        rest = tail
    }
    let mut gain = 1.;
    if let [key, value, tail @ ..] = rest
        && kw(key, "gain")
    {
        gain = number(value)?;
        ensure!((0.0..=4.0).contains(&gain), "gain must be 0 to 4");
        rest = tail;
    }
    let mix = if let Some(pos) = rest.iter().position(|k| kw(k, "mix")) {
        let m: Mix =
            serde_json::from_str(&rest[pos + 1..].join(" ")).context("invalid mix JSON")?;
        ensure!(
            (-1.0..=1.).contains(&m.pan)
                && (0.0..=1.).contains(&m.duck)
                && !(m.voice && m.duck > 0.)
                && (0.0..=1.).contains(&m.reverb)
                && (0.0..=1.).contains(&m.compress)
                && m.lowpass.is_none_or(|f| (20.0..=22000.0).contains(&f))
                && m.highpass.is_none_or(|f| (20.0..=22000.0).contains(&f))
                && match (m.highpass, m.lowpass) {
                    (Some(hp), Some(lp)) => hp < lp,
                    _ => true,
                },
            "invalid mix parameters"
        );
        rest = &rest[..pos];
        Some(m)
    } else {
        None
    };
    let (fade_in, fade_out) = match rest {
        [] => (0, 0),
        [key, a, b] if kw(key, "fade") => (
            parse_ticks(a, line, col, warnings)?,
            parse_ticks(b, line, col, warnings)?,
        ),
        _ => bail!("expected optional gain and fade durations"),
    };
    ensure!(fade_in + fade_out <= end - start, "fades exceed clip");
    Ok(Clip {
        mix,
        offset,
        asset: id(words[1])?,
        start,
        end,
        gain,
        fade_in,
        fade_out,
    })
}

/// Select the embedded face used by an editable text node.
pub fn text_font(value: &str) -> &'static str {
    if value
        .chars()
        .any(|c| ('\u{abc0}'..='\u{abff}').contains(&c))
    {
        "MeeteiMayek"
    } else if value
        .chars()
        .any(|c| ('\u{0980}'..='\u{09ff}').contains(&c))
    {
        "Bengali"
    } else if value
        .chars()
        .any(|c| ('\u{0900}'..='\u{097f}').contains(&c))
    {
        "Devanagari"
    } else {
        "Latin"
    }
}
