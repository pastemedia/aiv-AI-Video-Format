use aiv_ir::*;
use anyhow::{Context, Result, bail, ensure};
use std::collections::BTreeMap;
pub fn id(s: &str) -> Result<String> {
    ensure!(
        s.starts_with(|c: char| c.is_ascii_alphabetic())
            && s.bytes()
                .all(|x| x.is_ascii_alphanumeric() || b"_-".contains(&x)),
        "invalid identifier {s}"
    );
    Ok(s.into())
}
fn clean(line: &str) -> &str {
    let (mut quote, mut escape) = (false, false);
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
            return line[..i].trim();
        }
    }
    line.trim()
}
pub fn ticks(s: &str) -> Result<u64> {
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
    if r != 0 {
        eprintln!("AIV-W001 rounding {s} to nearest tick")
    }
    Ok((q + u128::from(2 * r > d || (2 * r == d && q % 2 == 1))).try_into()?)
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
fn field(s: &str) -> Result<(String, &str)> {
    let (k, v) = s.split_once(':').context("expected property")?;
    Ok((k.trim().to_ascii_lowercase(), v.trim()))
}
type Fields<'a> = BTreeMap<String, &'a str>;
fn add<'a>(p: &mut Fields<'a>, s: &'a str) -> Result<()> {
    let (k, v) = field(s)?;
    ensure!(p.insert(k.clone(), v).is_none(), "duplicate {k}");
    Ok(())
}
fn get<'a>(p: &mut Fields<'a>, key: &str) -> Result<&'a str> {
    p.remove(key).with_context(|| format!("missing {key}"))
}
fn size(p: &mut Fields) -> Result<Point> {
    let v = pair(get(p, "size")?)?;
    ensure!(v.iter().all(|x| *x > 0.), "invalid size");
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
        "scale" => ensure!((0.001..=100.).contains(&n), "Scale must be 0.001 to 100"),
        "opacity" => ensure!((0.0..=1.0).contains(&n), "Opacity must be 0 to 1"),
        "rotation" => (),
        _ => bail!("invalid track"),
    }
    Ok(n)
}
fn object(line: usize, name: &str, k: &str, mut p: Fields) -> Result<Node> {
    let center = pair(get(&mut p, "center")?)?;
    let layer = p.remove("layer").unwrap_or("0").parse()?;
    let color = if matches!(k, "image" | "group") {
        0
    } else {
        color(get(&mut p, "color")?)?
    };
    let shape = match k {
        "group" => Shape::Group {},
        "circle" => Shape::Circle(px(get(&mut p, "radius")?)?),
        "rect" => Shape::Rect(size(&mut p)?),
        "image" => Shape::Image {
            size: size(&mut p)?,
            asset: id(get(&mut p, "asset")?)?,
        },
        "text" => {
            let value: String = serde_json::from_str(get(&mut p, "text")?)?;
            ensure!(value.len() <= 4096, "text budget exceeded");
            let font = text_font(&value);
            Shape::Text {
                value,
                size: px(get(&mut p, "fontsize")?)?,
                font: format!("@{font}"),
            }
        }
        _ => bail!("unknown shape {k}"),
    };
    let form = p.remove("form").map(str::to_ascii_lowercase);
    if let Some(form) = &form {
        ensure!(
            k == "rect"
                && matches!(
                    form.as_str(),
                    "rect"
                        | "ellipse"
                        | "pill"
                        | "triangle"
                        | "diamond"
                        | "hexagon"
                        | "star"
                        | "light"
                ),
            "invalid rect Form"
        );
    }
    let gradient = p.remove("gradient").map(crate::color).transpose()?;
    ensure!(
        gradient.is_none() || !matches!(k, "image" | "group"),
        "Gradient cannot be used on images or groups"
    );
    let shadow = if let Some(s) = p.remove("shadow") {
        let s = compact_commas(s);
        let args: Vec<_> = s.split_whitespace().collect();
        ensure!(
            args.len() == 4 && k != "group",
            "expected Shadow: dx,dy blur color opacity on a visible shape"
        );
        let blur = number(args[1])?;
        ensure!((0.0..=64.).contains(&blur), "shadow blur must be 0 to 64");
        Some(Shadow {
            offset: pair(args[0])?,
            blur,
            color: crate::color(args[2])?,
            opacity: scalar("opacity", args[3])?,
        })
    } else {
        None
    };
    ensure!(
        form.as_deref() != Some("light") || (shadow.is_none() && gradient.is_none()),
        "light cannot take a shadow or gradient"
    );
    let typography = if let Some(raw) = p.remove("typography") {
        let v: Typography = serde_json::from_str(raw)?;
        ensure!(
            k == "text"
                && v.tracking.abs() <= 500.
                && (0.5..=4.).contains(&v.leading.unwrap_or(1.15))
                && matches!(v.align.as_deref(), None | Some("left" | "center" | "right")),
            "invalid typography or non-text layer"
        );
        ensure!(
            matches!(
                v.reveal.as_deref(),
                None | Some("typewriter" | "rise" | "wave")
            ) && v
                .seconds
                .is_none_or(|t| v.reveal.is_some() && (0.001..=86400.).contains(&t)),
            "invalid text reveal or seconds"
        );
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
    let mask = p.remove("mask").map(id).transpose()?;
    let clip = if let Some(raw) = p.remove("clip") {
        let v: [f64; 4] = serde_json::from_str(raw)?;
        ensure!(
            v.iter().all(|x| x.abs() <= 100000.) && v[2] > 0. && v[3] > 0.,
            "clip needs [x,y,positive width,positive height]"
        );
        Some(v)
    } else {
        None
    };
    let blend = p.remove("blend").map(str::to_ascii_lowercase);
    ensure!(
        matches!(
            blend.as_deref(),
            None | Some("normal" | "multiply" | "screen" | "overlay" | "add" | "difference")
        ),
        "unknown blend mode"
    );
    ensure!(
        (mask.is_none() && clip.is_none() && blend.is_none())
            || (k != "group" && form.as_deref() != Some("light")),
        "compositing requires painted artwork"
    );
    let mut tracks = BTreeMap::new();
    for key in ["rotation", "scale", "opacity"] {
        if let Some(value) = p.remove(key) {
            tracks.insert(
                key.into(),
                Track {
                    initial: scalar(key, value)?,
                    keys: vec![],
                },
            );
        }
    }
    let span = if let Some(value) = p.remove("span") {
        let v: Vec<_> = value.split_whitespace().collect();
        ensure!(
            matches!(v.len(), 2 | 3),
            "expected Span: start end [offset]"
        );
        let start = ticks(v[0])?;
        let end = ticks(v[1])?;
        let offset = ticks(v.get(2).unwrap_or(&"0s"))?;
        ensure!(start < end, "empty span");
        Some(Span { start, end, offset })
    } else {
        None
    };
    let parent = p.remove("parent").map(id).transpose()?;
    let pivot = p.remove("pivot").map(pair).transpose()?;
    ensure!(
        pivot.is_none() || k != "group",
        "group origin already defines its joint"
    );
    ensure!(p.is_empty(), "unexpected properties {:?}", p.keys());
    Ok(Node {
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
        moves: vec![],
        tracks,
    })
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
fn motion(s: &str) -> Result<(String, Motion)> {
    let s = compact_commas(s);
    let v: Vec<_> = s.split_whitespace().collect();
    ensure!(
        v.len() == 12
            && kw(v[2], "from")
            && kw(v[4], "to")
            && kw(v[6], "from")
            && kw(v[8], "to")
            && kw(v[10], "ease")
            && (kw(v[11], "linear") || kw(v[11], "smooth")),
        "bad Move"
    );
    Ok((
        id(v[1])?,
        Motion {
            from: pair(v[3])?,
            to: pair(v[5])?,
            start: ticks(v[7])?,
            end: ticks(v[9])?,
            smooth: kw(v[11], "smooth"),
        },
    ))
}
pub fn parse(src: &str) -> Result<Movie> {
    ensure!(src.len() <= 16 * 1024 * 1024, "source budget exceeded");
    let mut line = 1;
    let mut lines = src
        .lines()
        .enumerate()
        .filter_map(|(i, l)| {
            let s = clean(l);
            (!s.is_empty()).then_some((i + 1, s))
        })
        .peekable();
    let result = (|| -> Result<Movie> {
        let (i, first) = lines.next().context("empty source")?;
        line = i;
        let header_tokens: Vec<_> = first.split_whitespace().collect();
        ensure!(
            header_tokens.len() == 2 && kw(header_tokens[0], "AIV") && header_tokens[1] == "1.0",
            "expected AIV 1.0"
        );
        let mut h = Fields::new();
        while let Some((i, s)) = lines.next_if(|(_, s)| s.contains(':')) {
            line = i;
            add(&mut h, s)?;
        }
        let title: String = serde_json::from_str(get(&mut h, "title")?)?;
        ensure!(title.len() <= 4096, "title budget exceeded");
        let (w, hgt) = get(&mut h, "size")?
            .split_once(['x', 'X'])
            .context("expected WxH")?;
        let size = [w.trim().parse()?, hgt.trim().parse()?];
        ensure!(
            size.iter().all(|n| (1..=8192).contains(n)) && size[0] * size[1] <= 16777216,
            "canvas budget exceeded"
        );
        let rate = get(&mut h, "fps")?;
        let (a, b) = rate.split_once('/').unwrap_or((rate, "1"));
        let fps: [u32; 2] = [a.parse()?, b.parse()?];
        ensure!(
            fps[1] > 0 && fps[1] <= 100000 && fps[0] >= fps[1] && fps[0] <= 240 * fps[1],
            "bad FPS"
        );
        let duration = ticks(get(&mut h, "duration")?)?;
        ensure!(
            duration > 0 && duration <= 48000 * 86400 && h.is_empty(),
            "bad duration or header"
        );
        let mut scenes = vec![];
        let mut last = 0;
        let mut ids = std::collections::HashSet::new();
        while let Some((i, s)) = lines.next() {
            line = i;
            let v: Vec<_> = s.split_whitespace().collect();
            ensure!(
                v.len() == 6 && kw(v[0], "scene") && kw(v[2], "from") && kw(v[4], "to"),
                "expected Scene"
            );
            let (start, end) = (ticks(v[3])?, ticks(v[5])?);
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
                transition: None,
                nodes: vec![],
                notes: vec![],
                audio: vec![],
            };
            let mut bg = false;
            let mut moves = vec![];
            let mut tracks = vec![];
            let mut names = BTreeMap::new();
            loop {
                let (i, s) = lines.next().context("missing scene End")?;
                line = i;
                if kw(s, "end") {
                    break;
                }
                let words: Vec<_> = s.split_whitespace().collect();
                if kw(words[0], "clip") {
                    ensure!(sc.audio.len() < 32, "audio clip budget exceeded");
                    sc.audio.push(clip(&words, end - start)?);
                } else if kw(words[0], "object") {
                    ensure!(
                        words.len() == 3
                            && sc.nodes.len() < 10000
                            && names.insert(words[1], sc.nodes.len()).is_none(),
                        "invalid or duplicate object"
                    );
                    let mut p = Fields::new();
                    loop {
                        let (j, t) = lines.next().context("missing object End")?;
                        line = j;
                        if kw(t, "end") {
                            break;
                        }
                        add(&mut p, t)?;
                    }
                    line = i;
                    sc.nodes
                        .push(object(i, words[1], &words[2].to_ascii_lowercase(), p)?)
                } else if ["rotate", "scale", "opacity"]
                    .iter()
                    .any(|k| kw(words[0], k))
                {
                    ensure!(
                        words.len() == 12
                            && kw(words[2], "from")
                            && kw(words[4], "to")
                            && kw(words[6], "from")
                            && kw(words[8], "to")
                            && kw(words[10], "ease")
                            && (kw(words[11], "linear") || kw(words[11], "smooth")),
                        "invalid animation"
                    );
                    let prop = if kw(words[0], "rotate") {
                        "rotation"
                    } else if kw(words[0], "scale") {
                        "scale"
                    } else {
                        "opacity"
                    };
                    tracks.push((
                        i,
                        words[1],
                        prop,
                        Key {
                            start: ticks(words[7])?,
                            end: ticks(words[9])?,
                            from: scalar(prop, words[3])?,
                            to: scalar(prop, words[5])?,
                            smooth: kw(words[11], "smooth"),
                        },
                    ));
                } else if kw(words[0], "move") {
                    moves.push((i, motion(s)?))
                } else {
                    let (k, val) = field(s)?;
                    match k.as_str() {
                        "transition" if contiguous && sc.transition.is_none() => {
                            let args: Vec<_> = val.split_whitespace().collect();
                            ensure!(args.len() == 2, "expected transition and duration");
                            let kind = args[0].to_ascii_lowercase();
                            let duration = ticks(args[1])?;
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
                        "grade" if sc.grade.is_none() => {
                            let g: Grade = serde_json::from_str(val)?;
                            ensure!(
                                matches!(
                                    g.filter.as_deref(),
                                    None | Some("noir" | "sunset" | "teal" | "vintage")
                                ) && g.exposure.abs() <= 3.
                                    && (0.0..=3.).contains(&g.saturation.unwrap_or(1.))
                                    && (0.0..=3.).contains(&g.contrast.unwrap_or(1.))
                                    && (0.0..=1.).contains(&g.vignette)
                                    && (0.0..=1.).contains(&g.grain),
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
                        _ => bail!("unexpected {k}"),
                    }
                }
            }
            for (i, (target, m)) in moves {
                line = i;
                let idx = *names
                    .get(target.as_str())
                    .with_context(|| format!("AIV-E021 unknown object {target}"))?;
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
            for (i, target, prop, k) in tracks {
                line = i;
                let idx = *names
                    .get(target)
                    .with_context(|| format!("AIV-E021 unknown object {target}"))?;
                let track = sc.nodes[idx]
                    .tracks
                    .entry(prop.into())
                    .or_insert_with(|| Track {
                        initial: if prop == "rotation" { 0. } else { 1. },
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
            ensure!(
                sc.nodes
                    .iter()
                    .all(|n| n.span.as_ref().is_none_or(|s| s.end <= end - start)),
                "span exceeds scene"
            );
            for node in &sc.nodes {
                line = node.line;
                if let Some(mask) = &node.mask {
                    let target = &sc.nodes[*names
                        .get(mask.as_str())
                        .with_context(|| format!("unknown mask {mask}"))?];
                    ensure!(
                        target.mask.is_none()
                            && target.blend.is_none()
                            && target.shadow.is_none()
                            && target.form.as_deref() != Some("light")
                            && !matches!(target.shape, Shape::Group {}),
                        "mask source must be plain artwork without shadow, blend or another mask"
                    );
                }
                if let Some(seconds) = node.typography.as_ref().and_then(|v| v.seconds) {
                    ensure!(
                        seconds * 48000.
                            <= node.span.as_ref().map_or(end - start, |s| s.end - s.start) as f64
                                + 1e-6,
                        "text reveal exceeds layer"
                    );
                }
                let mut parent = node.parent.as_deref();
                let mut depth = 0;
                while let Some(id) = parent {
                    ensure!(id != node.id, "parent cycle at {}", node.id);
                    depth += 1;
                    ensure!(depth <= 24, "parent cycle or hierarchy deeper than 24");
                    let idx = *names
                        .get(id)
                        .with_context(|| format!("unknown parent {id}"))?;
                    parent = sc.nodes[idx].parent.as_deref();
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
        })
    })();
    result.with_context(|| format!("AIV-E001 line {line} column 1"))
}

fn clip(words: &[&str], duration: u64) -> Result<Clip> {
    ensure!(
        words.len() >= 6 && kw(words[2], "from") && kw(words[4], "to"),
        "expected Clip asset from start to end"
    );
    let start = ticks(words[3])?;
    let end = ticks(words[5])?;
    ensure!(start < end && end <= duration, "clip outside scene");
    let mut rest = &words[6..];
    let mut offset = None;
    if let [k, v, tail @ ..] = rest
        && kw(k, "offset")
    {
        offset = Some(ticks(v)?);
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
                && !(m.voice && m.duck > 0.),
            "pan must be -1..1, duck 0..1, voice cannot duck itself"
        );
        rest = &rest[..pos];
        Some(m)
    } else {
        None
    };
    let (fade_in, fade_out) = match rest {
        [] => (0, 0),
        [key, a, b] if kw(key, "fade") => (ticks(a)?, ticks(b)?),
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
