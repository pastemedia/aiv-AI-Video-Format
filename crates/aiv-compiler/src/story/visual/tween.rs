//! Resample closed outlines by arc length, then align winding and phase.
use super::*;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::story) struct Tween {
    pub(super) id: String,
    shapes: Vec<String>,
    repeat: Option<u64>,
    #[serde(skip)]
    outlines: Vec<Vec<Command>>,
}

const POINTS: usize = 64;
fn distance(a: Point, b: Point) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}
fn outline(shape: &str) -> Result<Vec<Point>> {
    let commands = path(match shape {
        "circle" => "M50 5C75 5 95 25 95 50S75 95 50 95S5 75 5 50S25 5 50 5Z",
        "square" => "M8 8H92V92H8Z",
        "diamond" => "M50 2L98 50 50 98 2 50Z",
        "star" => "M50 2L63 34 98 37 71 60 80 95 50 76 20 95 29 60 2 37 37 34Z",
        "heart" => "M50 94C-42 30 27 -19 50 24C73 -19 142 30 50 94Z",
        "triangle" => "M50 4L98 92H2Z",
        d => d,
    })?;
    ensure!(
        commands.last().unwrap().0 == 'Z'
            && commands[1..commands.len() - 1]
                .iter()
                .all(|c| matches!(c.0, 'L' | 'Q' | 'C')),
        "tween needs one closed outline per shape"
    );
    let start = commands[0].1[0];
    let mut points = vec![start];
    for cmd in &commands[1..] {
        let a = *points.last().unwrap();
        match cmd.1.as_slice() {
            [] => points.push(start),
            [p] => points.push(*p),
            controls => {
                for step in 1..=24 {
                    let t = step as f64 / 24.;
                    let mut curve = [a; 4];
                    curve[1..=controls.len()].copy_from_slice(controls);
                    for n in (1..=controls.len()).rev() {
                        for i in 0..n {
                            curve[i] = mix(curve[i], curve[i + 1], t);
                        }
                    }
                    points.push(curve[0]);
                }
            }
        }
    }
    let area: f64 = points
        .windows(2)
        .map(|p| p[0][0] * p[1][1] - p[1][0] * p[0][1])
        .sum();
    ensure!(area.abs() > 0.001, "tween shape needs nonzero area");
    if area < 0. {
        points.reverse();
    }
    points.dedup();
    let length: f64 = points.windows(2).map(|p| distance(p[0], p[1])).sum();
    let (mut edge, mut before) = (0, 0.);
    let mut out = vec![];
    for i in 0..POINTS {
        let at = length * i as f64 / POINTS as f64;
        loop {
            let (a, b) = (points[edge], points[edge + 1]);
            let span = distance(a, b);
            if at <= before + span {
                out.push(mix(a, b, (at - before) / span));
                break;
            }
            edge += 1;
            before += span;
        }
    }
    Ok(out)
}

pub(super) fn prepare(tweens: &mut [Tween]) -> Result<()> {
    ensure!(tweens.len() <= 32, "maximum 32 tweens");
    let mut ids = BTreeSet::new();
    for seq in tweens {
        ensure!(
            ids.insert(name(Some(&seq.id), "", 0)?) && (2..=9).contains(&seq.shapes.len()),
            "use unique tween ids and 2–9 shapes"
        );
        let repeat = seq.repeat.unwrap_or(1);
        ensure!(
            (1..=8).contains(&repeat) && (repeat == 1 || seq.shapes.first() == seq.shapes.last()),
            "repeat needs 1–8 cycles and a closed loop"
        );
        let mut previous: Option<Vec<Point>> = None;
        for shape in &seq.shapes {
            let mut pts = outline(shape).with_context(|| format!("tween {}", seq.id))?;
            if let Some(prev) = &previous {
                let score = |k: usize| {
                    prev.iter()
                        .enumerate()
                        .map(|(i, &p)| distance(p, pts[(i + k) % POINTS]).powi(2))
                        .sum::<f64>()
                };
                let offset = (0..POINTS)
                    .min_by(|&a, &b| score(a).total_cmp(&score(b)))
                    .unwrap();
                pts.rotate_left(offset);
            }
            let mut commands: Vec<_> = pts.iter().map(|&p| Command('L', vec![p])).collect();
            commands[0].0 = 'M';
            commands.push(Command('Z', vec![]));
            seq.outlines.push(commands);
            previous = Some(pts);
        }
    }
    Ok(())
}
impl Tween {
    fn spans(&self) -> u64 {
        (self.shapes.len() - 1) as u64 * self.repeat.unwrap_or(1)
    }
    pub(super) fn samples(&self, n: u64, len: u64) -> Result<u64> {
        let spans = self.spans();
        ensure!(
            n > spans && len > spans,
            "tween needs at least one frame per shape"
        );
        Ok(1 + ((n - 1) / spans) * spans)
    }
    pub(super) fn frame(&self, i: u64, n: u64) -> String {
        let step = (n - 1) / self.spans();
        let segment = i.min(n - 2) / step;
        let index = segment as usize % (self.shapes.len() - 1);
        let t = (i - segment * step) as f64 / step as f64;
        trace(
            &self.outlines[index],
            &self.outlines[index + 1],
            t * t * (3. - 2. * t),
            false,
        )
    }
}
