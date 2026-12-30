//! Split only automatic captions. Each run remains an ordinary editable text node.
use super::*;

struct Run<'a> {
    text: &'a str,
    width: f64,
    gap: f64,
}

fn measure(text: &str) -> Result<(Vec<Run<'_>>, f64)> {
    let mut boundaries = vec![0];
    let mut last = None;
    for (i, c) in text.char_indices() {
        if c.is_whitespace() || matches!(c, '\u{200c}' | '\u{200d}') {
            continue;
        }
        let font = match c {
            '।' | '॥' if last == Some("Bengali") => "Bengali",
            ',' | '.' | '?' | '!' | ':' | ';' if matches!(last, Some("Bengali" | "Devanagari")) => {
                last.unwrap()
            }
            _ => aiv_language::text_font(c.encode_utf8(&mut [0; 4])),
        };
        if last.is_some_and(|f| f != font) {
            ensure!(boundaries.len() < 64, "too many script changes in caption");
            boundaries.push(i);
        }
        last = Some(font);
    }
    boundaries.push(text.len());
    let mut runs = vec![];
    let mut total = 0.;
    for pair in boundaries.windows(2) {
        let raw = &text[pair[0]..pair[1]];
        let text = raw.trim();
        ensure!(!text.is_empty(), "empty caption");
        let font = format!("@{}", aiv_language::text_font(text));
        let width = aiv_assets::advance_em(&font, text)?;
        let gap = if raw.ends_with(char::is_whitespace) {
            0.26
        } else {
            0.
        };
        runs.push(Run { text, width, gap });
        total += width + gap;
    }
    Ok((runs, total))
}

pub(super) fn place(
    layers: &mut Vec<Layer>,
    plate: &Layer,
    label: &Layer,
    middle: [f64; 2],
    free: &mut [f64; 9],
) -> Result<()> {
    let text = label.text.as_deref().context("missing caption")?.trim();
    ensure!(
        text.len() <= 4096 && !text.contains(['\n', '\r']),
        "use single-line captions up to 4096 bytes"
    );
    let max_width = middle[0] * 1.84;
    let preferred = middle[1] * 0.1;
    let mut lines = vec![measure(text)?];
    // Keep a substantial translation on its own line when the script changes.
    let split = match lines[0].0.as_slice() {
        [a, b] if a.gap > 0. && a.width.min(b.width) > 8. => Some(a.text.len()),
        _ if (lines[0].1 + 1.6) * preferred > max_width => {
            // Break between words only, keeping conjuncts and combining marks together.
            let half = text.chars().count() / 2;
            text.char_indices()
                .enumerate()
                .filter(|(_, (_, c))| c.is_whitespace())
                .min_by_key(|(i, _)| i.abs_diff(half))
                .map(|(_, (i, _))| i)
        }
        _ => None,
    };
    if let Some(i) = split {
        lines = vec![measure(text[..i].trim())?, measure(text[i..].trim())?];
    }
    let n = lines.len();
    let start = plate.start.unwrap();
    let row = free
        .windows(n)
        .position(|window| window.iter().all(|&t| t <= start))
        .context("too many simultaneous captions")?;
    free[row..row + n].fill(plate.end.unwrap());
    let widest = lines.iter().map(|line| line.1).fold(0., f64::max);
    let font = preferred.min(max_width / (widest + 1.6)).max(1.);
    let baseline = middle[1] * (1.82 - row as f64 * 0.2);
    let mut backing = plate.clone();
    backing.center = Some([middle[0], baseline - (n - 1) as f64 * middle[1] * 0.1]);
    backing.size = Some([
        (widest + 1.6) * font,
        middle[1] * (0.17 + 0.2 * (n - 1) as f64),
    ]);
    layers.push(backing);
    let mut index = 0;
    for (line, (runs, width)) in lines.into_iter().enumerate() {
        let mut x = middle[0] - width * font / 2.;
        let y = baseline - (n - 1 - line) as f64 * middle[1] * 0.2;
        for run in runs {
            let mut part = label.clone();
            index += 1;
            if index > 1 {
                part.id = Some(format!("{}__run{index}", label.id.as_deref().unwrap()));
            }
            part.text = Some(run.text.into());
            part.font = Some(font);
            part.center = Some([x + run.width * font / 2., y]);
            x += (run.width + run.gap) * font;
            ensure!(layers.len() < 4096, "caption layer budget exceeded");
            layers.push(part);
        }
    }
    Ok(())
}
