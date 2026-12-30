//! Resolve reusable clothing without changing the identity or joints of an actor.
use super::*;
#[derive(Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Age {
    Child,
    #[default]
    Adult,
    Senior,
}
#[derive(Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Build {
    Slim,
    #[default]
    Regular,
    Broad,
}
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Hat {
    Cap,
    Beanie,
    Beret,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(in crate::story) struct Wardrobe {
    id: String,
    outfit: Outfit,
    shirt: Option<String>,
    pants: Option<String>,
    shoes: Option<String>,
    hat: Option<Hat>,
    hat_color: Option<String>,
    scarf: Option<String>,
    cape: Option<String>,
}
pub(in crate::story) fn prepare(story: &mut Story) -> Result<()> {
    ensure!(story.wardrobes.len() <= 64, "maximum 64 wardrobes");
    let mut ids = BTreeSet::new();
    for w in &mut story.wardrobes {
        ensure!(
            ids.insert(name(Some(&w.id), "", 0)?),
            "duplicate wardrobe {}",
            w.id
        );
        ensure!(
            w.hat.is_some() || w.hat_color.is_none(),
            "wardrobe hatColor needs hat"
        );
        for c in [
            &mut w.shirt,
            &mut w.pants,
            &mut w.shoes,
            &mut w.hat_color,
            &mut w.scarf,
            &mut w.cape,
        ]
        .into_iter()
        .flatten()
        {
            if let Some(p) = story.illustration {
                p.resolve(c);
            }
            color(c)?;
        }
    }
    for c in &mut story.characters {
        if let Some(s) = &mut c.human
            && let Some(id) = s.wardrobe.take()
        {
            s.wear(&story.wardrobes, &id)?;
        }
    }
    Ok(())
}
impl Style {
    pub(super) fn head_scale(&self) -> f64 {
        self.head_scale.unwrap_or(match self.age {
            Age::Child => 1.19,
            Age::Adult => 1.,
            Age::Senior => 0.97,
        })
    }
    pub(super) fn torso_width(&self) -> f64 {
        self.torso_width.unwrap_or(match self.build {
            Build::Slim => 0.87,
            Build::Regular => 1.,
            Build::Broad => 1.17,
        })
    }
    pub(in crate::story) fn wear(&mut self, wardrobes: &[Wardrobe], key: &str) -> Result<()> {
        let w = wardrobes
            .iter()
            .find(|w| w.id == key)
            .with_context(|| format!("unknown wardrobe {key}"))?;
        self.outfit = w.outfit.clone();
        for (dest, src) in [
            (&mut self.shirt, &w.shirt),
            (&mut self.pants, &w.pants),
            (&mut self.shoes, &w.shoes),
        ] {
            if let Some(c) = src {
                dest.clone_from(c);
            }
        }
        self.hat = w.hat;
        self.hat_color.clone_from(&w.hat_color);
        self.cape.clone_from(&w.cape);
        self.scarf.clone_from(&w.scarf);
        Ok(())
    }
}
