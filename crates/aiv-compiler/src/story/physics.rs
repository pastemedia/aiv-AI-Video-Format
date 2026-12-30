//! Bounded 2D simulation at authoring time. Playback only needs ordinary tracks.
use super::*;
mod secondary;
pub(super) use secondary::cloth;
type Point = [f64; 2];

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Body {
    #[serde(default)]
    velocity: Point,
    mass: Option<f64>,
    bounce: Option<f64>,
    #[serde(default, rename = "static")]
    pinned: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Link {
    from: String,
    to: String,
    length: Option<f64>,
    color: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Water {
    level: f64,
    color: Option<String>,
}

struct Particle {
    layer: usize,
    pos: Point,
    half: Point,
    velocity: Point,
    inv: f64,
    bounce: f64,
    round: bool,
    samples: Vec<(u64, Point)>,
}
fn sub(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1]]
}
fn length(v: Point) -> f64 {
    v[0].hypot(v[1])
}
fn normal(v: Point) -> Point {
    let d = length(v);
    if d < 1e-9 { [1., 0.] } else { v.map(|x| x / d) }
}

// The normal points from a towards b. For a disk near a box corner use
// the nearest point, falling back to the shallowest axis inside the box.
fn contact(a: &Particle, b: &Particle) -> Option<(Point, f64)> {
    let d = sub(b.pos, a.pos);
    let overlap: [f64; 2] = std::array::from_fn(|i| a.half[i] + b.half[i] - d[i].abs());
    if overlap.iter().any(|&v| v <= 0.) {
        return None;
    }
    if a.round && b.round {
        let depth = a.half[0] + b.half[0] - length(d);
        return (depth > 0.).then(|| (normal(d), depth));
    }
    if a.round != b.round {
        let (disk, rect) = if a.round { (a, b) } else { (b, a) };
        let v = std::array::from_fn(|i| d[i] - d[i].clamp(-rect.half[i], rect.half[i]));
        let dist = length(v);
        if dist > 0. {
            return (dist < disk.half[0]).then(|| (normal(v), disk.half[0] - dist));
        }
    }
    let axis = usize::from(overlap[1] < overlap[0]);
    let mut n = [0.; 2];
    n[axis] = d[axis].signum();
    Some((n, overlap[axis]))
}

fn resolve(a: &mut Particle, b: &mut Particle, n: Point, depth: f64, joint: bool) {
    let inv = a.inv + b.inv;
    let v = sub(b.velocity, a.velocity);
    let closing = v[0] * n[0] + v[1] * n[1];
    let restitution = if joint || closing > -12. {
        0.
    } else {
        a.bounce.min(b.bounce)
    };
    let impulse = if joint || closing < 0. {
        -closing * (1. + restitution)
    } else {
        0.
    };
    for (i, axis) in n.into_iter().enumerate() {
        let delta = axis / inv;
        a.pos[i] -= depth * delta * a.inv;
        b.pos[i] += depth * delta * b.inv;
        a.velocity[i] -= impulse * delta * a.inv;
        b.velocity[i] += impulse * delta * b.inv;
    }
}
fn pair(items: &mut [Particle], a: usize, b: usize) -> (&mut Particle, &mut Particle) {
    if a > b {
        let (y, x) = pair(items, b, a);
        return (x, y);
    }
    let (left, right) = items.split_at_mut(b);
    (&mut left[a], &mut right[0])
}
impl Particle {
    fn new(layer: usize, l: &Layer, b: Body, bounds: Point) -> Result<Self> {
        ensure!(
            matches!(l.kind.as_str(), "circle" | "rect")
                && !l.cloth
                && !l.fixed
                && l.parent.is_none()
                && l.pivot.is_none()
                && l.rotation.unwrap_or(0.) == 0.
                && l.parallax.unwrap_or(1.) == 1.
                && l.count.unwrap_or(1) == 1
                && l.keys.is_empty()
                && l.start.unwrap_or(0.) == 0.
                && l.end.is_none(),
            "body needs a single full-scene unrotated root circle or rect without keys"
        );
        let mass = b.mass.unwrap_or(1.);
        let bounce = b.bounce.unwrap_or(0.65);
        ensure!(
            (0.01..=1000.).contains(&mass)
                && (0.0..=1.).contains(&bounce)
                && length(b.velocity) <= 3000.
                && (!b.pinned || b.velocity == [0.; 2]),
            "invalid body mass, bounce or velocity"
        );
        let half = world::extent(l).map(|x| x * 0.5 * l.scale.unwrap_or(1.));
        let pos = l.center.unwrap_or(bounds.map(|x| x / 2.));
        ensure!(
            (0..2).all(|i| half[i] >= 2. && pos[i] >= half[i] && pos[i] + half[i] <= bounds[i]),
            "body must fit inside the walls and floor, minimum diameter 4 px"
        );
        Ok(Self {
            layer,
            pos,
            half,
            velocity: b.velocity,
            inv: if b.pinned { 0. } else { 1. / mass },
            bounce,
            round: l.kind == "circle",
            samples: vec![(0, pos)],
        })
    }
    fn confine(&mut self, bounds: Point) {
        for (i, limit) in bounds.into_iter().enumerate() {
            let p = self.pos[i].clamp(self.half[i], limit - self.half[i]);
            if (self.pos[i] - p) * self.velocity[i] > 0. {
                self.velocity[i] = if self.velocity[i].abs() < 12. {
                    0.
                } else {
                    -self.velocity[i] * self.bounce
                };
            }
            self.pos[i] = p;
        }
    }
}

// Retain the largest deviations from linear interpolation first. Short
// impacts survive the 128-key limit even in a long, mostly still shot.
fn bake(l: &mut Layer, samples: &[(u64, Point)]) {
    let last = samples.len() - 1;
    let mut selected = BTreeSet::from([0, last]);
    let mut heap = std::collections::BinaryHeap::new();
    let measure = |a: usize, b: usize, heap: &mut std::collections::BinaryHeap<_>| {
        let (t, p) = samples[a];
        let (end, q) = samples[b];
        let mut worst = (0u64, 0);
        for (i, &(at, actual)) in samples.iter().enumerate().take(b).skip(a + 1) {
            let u = (at - t) as f64 / (end - t) as f64;
            let error = length(sub(
                actual,
                std::array::from_fn(|j| p[j] + (q[j] - p[j]) * u),
            ));
            worst = worst.max(((error * 1000.) as u64, i));
        }
        if worst.0 > 150 {
            heap.push((worst.0, worst.1, a, b));
        }
    };
    measure(0, last, &mut heap);
    while selected.len() < 129 {
        let Some((_, i, a, b)) = heap.pop() else {
            break;
        };
        selected.insert(i);
        measure(a, i, &mut heap);
        measure(i, b, &mut heap);
    }
    l.center = Some(samples[0].1);
    for i in selected.into_iter().skip(1) {
        l.keys.push(Key {
            at: samples[i].0 as f64 / 1000.,
            center: Some(samples[i].1),
            ease: Some("linear".into()),
            ..Default::default()
        });
    }
}

pub(super) fn simulate(scene: &mut Scene, size: [u32; 2], work: &mut u64) -> Result<()> {
    let [w, h] = size.map(f64::from);
    let floor = scene.floor.unwrap_or(h);
    let gravity = scene.gravity.unwrap_or(980.);
    let duration = ms(scene.duration)?;
    ensure!(
        (0.0..=5000.).contains(&gravity) && floor > 0. && floor <= h,
        "gravity must be 0–5000 and floor inside canvas"
    );
    let bounds = [w, floor];
    let mut bodies = Vec::new();
    for (i, l) in scene.layers.iter_mut().enumerate() {
        if let Some(b) = l.body.take() {
            ensure!(bodies.len() < 16, "maximum 16 bodies");
            bodies.push(Particle::new(i, l, b, bounds).with_context(|| format!("layers[{i}]"))?);
        }
    }
    let mut joints = vec![];
    ensure!(scene.constraints.len() <= 32, "maximum 32 constraints");
    for link in &scene.constraints {
        let find = |id: &str| {
            bodies
                .iter()
                .position(|b| scene.layers[b.layer].id.as_deref() == Some(id))
                .with_context(|| format!("unknown body {id}"))
        };
        let (a, b) = (find(&link.from)?, find(&link.to)?);
        let initial = length(sub(bodies[a].pos, bodies[b].pos));
        let rest = link.length.unwrap_or(initial);
        ensure!(
            a != b && bodies[a].inv + bodies[b].inv > 0. && rest >= 1. && rest <= length(bounds),
            "invalid distance constraint"
        );
        joints.push((a, b, rest));
    }
    if bodies.is_empty() && scene.water.is_none() {
        return Ok(());
    }
    ensure!(
        (16..=12000).contains(&duration),
        "use physics shots of 16 ms to 12 seconds"
    );
    let level = scene.water.as_ref().map(|q| q.level).unwrap_or(h + 1.);
    ensure!(
        scene.water.is_none() || (0. < level && level < floor),
        "water level must be above floor and inside canvas"
    );
    // Limit travel per substep for small fast bodies.
    let radius = bodies
        .iter()
        .flat_map(|b| b.half)
        .fold(f64::INFINITY, f64::min);
    let mut hits = vec![];
    let mut elapsed = 0;
    while elapsed < duration && !bodies.is_empty() {
        let speed = bodies.iter().map(|b| length(b.velocity)).fold(0., f64::max);
        let step = (duration - elapsed).min((radius * 1000. / (speed + 20.)).clamp(1., 4.) as u64);
        let dt = step as f64 / 1000.;
        *work += (bodies.len() * bodies.len() + joints.len()) as u64;
        ensure!(*work <= 4_000_000, "physics workload exceeded");
        for b in bodies.iter_mut().filter(|b| b.inv > 0.) {
            let bottom = b.pos[1] + b.half[1];
            let submerged = ((bottom - level) / (2. * b.half[1])).clamp(0., 1.);
            b.velocity[1] += gravity * (1. - 1.9 * submerged) * dt;
            for i in 0..2 {
                b.velocity[i] *= 1. - 4. * submerged * dt;
                b.pos[i] += b.velocity[i] * dt;
            }
            if bottom < level
                && b.pos[1] + b.half[1] >= level
                && b.velocity[1] > 80.
                && hits.len() < 16
            {
                hits.push((elapsed + step, b.pos[0], b.velocity[1]));
            }
        }
        for _ in 0..5 {
            for &(i, j, rest) in &joints {
                let (a, b) = pair(&mut bodies, i, j);
                let d = sub(b.pos, a.pos);
                resolve(a, b, normal(d), rest - length(d), true);
            }
            for i in 0..bodies.len() {
                for j in i + 1..bodies.len() {
                    let (a, b) = pair(&mut bodies, i, j);
                    if a.inv + b.inv > 0.
                        && let Some((n, depth)) = contact(a, b)
                    {
                        resolve(a, b, n, depth, false);
                    }
                }
            }
            for b in &mut bodies {
                b.confine(bounds);
            }
        }
        elapsed += step;
        for b in &mut bodies {
            b.samples.push((elapsed, b.pos));
        }
    }
    for (i, &(a, b, rest)) in joints.iter().enumerate() {
        if let Some(tint) = &scene.constraints[i].color {
            scene
                .layers
                .push(rod(i, &bodies[a], &bodies[b], rest, color(tint)?));
        }
    }
    for b in bodies {
        let l = &mut scene.layers[b.layer];
        if b.inv > 0. {
            bake(l, &b.samples)
        } else {
            l.center = Some(b.pos)
        }
    }
    if let Some(q) = &scene.water {
        secondary::water(&mut scene.layers, q, [w, h], duration, &hits)?;
    }
    Ok(())
}

// Render optional links behind the endpoints. Unwrap angles to avoid a
// spurious full turn when a pendulum crosses the atan2 branch cut.
fn rod(i: usize, a: &Particle, b: &Particle, rest: f64, tint: &str) -> Layer {
    let mut layer = Layer {
        id: Some(format!("rod{i}")),
        kind: "pill".into(),
        depth: -1,
        size: Some([rest, 4.]),
        color: Some(tint.into()),
        ..Default::default()
    };
    let n = 128.min(a.samples.len() - 1);
    let mut angle = 0.;
    for j in 0..=n {
        let k = j * (a.samples.len() - 1) / n;
        let (t, p) = a.samples[k];
        let q = b.samples[k].1;
        let [x, y] = sub(q, p);
        angle += (y.atan2(x).to_degrees() - angle + 180.).rem_euclid(360.) - 180.;
        let center = Some([p[0] + x / 2., p[1] + y / 2.]);
        if j == 0 {
            layer.center = center;
            layer.rotation = Some(angle);
        } else {
            layer.keys.push(Key {
                at: t as f64 / 1000.,
                center,
                rotation: Some(angle),
                ease: Some("linear".into()),
                ..Default::default()
            });
        }
    }
    layer
}
