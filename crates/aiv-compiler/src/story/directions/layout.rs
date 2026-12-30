//! Divide the stage at the midpoints between named pieces. Each approach
//! stays inside its own interval even when actors arrive at different times.
use super::*;

#[derive(Clone)]
pub(super) struct Item {
    kind: String,
    id: String,
    x: f64,
    pub(super) actor: Option<String>,
}

impl Shot {
    pub(super) fn place_item(&mut self, words: &[&str]) -> Result<()> {
        let [kind, id, at, position] = words else {
            bail!("try Place chair west at 30%")
        };
        ensure!(
            matches!(self.place, "library" | "cafe" | "classroom" | "lounge"),
            "Place requires an indoor scene"
        );
        ensure!(!self.link.keep, "Continue inherits the existing layout");
        ensure!(self.subjects.is_empty(), "place furniture before actors");
        let kind = kind.to_ascii_lowercase();
        ensure!(
            matches!(kind.as_str(), "chair" | "door" | "table" | "planter")
                && at.eq_ignore_ascii_case("at"),
            "try Place chair west at 30%"
        );
        name(Some(id), "", 0)?;
        ensure!(id.len() <= 50, "furniture name exceeds 50 bytes");
        let x = position
            .strip_suffix('%')
            .context("use a percentage like 30%")?
            .parse::<u8>()?;
        ensure!((10..=90).contains(&x), "position must be 10%–90%");
        let x = f64::from(x) / 100.;
        ensure!(self.furniture.len() < 6, "maximum six pieces of furniture");
        for item in &self.furniture {
            ensure!(item.id != *id, "duplicate furniture {id}");
            ensure!(
                (item.x - x).abs() >= 0.119999,
                "space furniture at least 12% apart"
            );
        }
        self.furniture.push(Item {
            kind,
            id: id.to_string(),
            x,
            actor: None,
        });
        Ok(())
    }

    pub(super) fn assign(&mut self, actor: &str, id: &str) -> Result<()> {
        name(Some(actor), "", 0)?;
        let mut assigned = self.furniture.iter().filter_map(|f| f.actor.as_deref());
        ensure!(
            !assigned.clone().any(|a| a == actor),
            "duplicate actor {actor}"
        );
        ensure!(
            assigned.by_ref().count() < 4,
            "maximum four actors per scene"
        );
        let target = self
            .furniture
            .iter_mut()
            .find(|f| f.id == id)
            .with_context(|| format!("unknown destination {id}, place it first"))?;
        ensure!(target.actor.is_none(), "destination {id} already occupied");
        target.actor = Some(actor.to_string());
        Ok(())
    }
}

pub(super) fn emit(mut items: Vec<Item>, w: f64, h: f64, cast: &mut Vec<Value>) -> Vec<Value> {
    items.sort_by(|a, b| a.x.total_cmp(&b.x));
    let floor = h * 0.83;
    let mut layers = Vec::new();
    for (i, item) in items.iter().enumerate() {
        let x = w * item.x;
        let left = if i == 0 {
            x
        } else {
            (item.x - items[i - 1].x) * w / 2.
        };
        let right = items
            .get(i + 1)
            .map_or(w - x, |next| (next.x - item.x) * w / 2.);
        let (width, height) = match item.kind.as_str() {
            "chair" => (104., 135.),
            "table" => (216., 130.),
            "door" => (202., 410.),
            _ => (92., 112.),
        };
        let unit = (h / 760.).min(left.min(right) / (width / 2. + 16.));
        let scale = if item.actor.is_some() {
            let clearance = if item.kind == "chair" {
                150.
            } else {
                width / 2. + 190.
            };
            unit.min(left.max(right) / clearance)
                .min(left.min(right) / 115.)
        } else {
            unit
        };
        let target = format!("item_{}", item.id);
        layers.push(json!({"kind":"prop","prop":item.kind,"id":target,"center":[x,floor-height*scale/2.],"size":[width*scale,height*scale],"depth":-990}));
        if let Some(actor) = &item.actor {
            ensure_actor(cast, actor);
            let start = if left >= right {
                x - left + 75. * scale
            } else {
                x + right - 75. * scale
            };
            layers.push(json!({"kind":"character","id":format!("visitor{i}"),"character":actor,"scale":scale,"center":[start,floor-190.*scale],"goTo":target}));
        }
    }
    layers
}
