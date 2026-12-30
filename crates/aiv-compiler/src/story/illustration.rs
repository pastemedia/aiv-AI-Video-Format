//! Resolve palette names at authoring time. Playback only sees inert SVG.
use super::*;

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Palette {
    Coastal,
    Storybook,
    Noir,
}

impl Palette {
    pub(super) fn resolve(self, value: &mut String) {
        for (name, paint) in ["{{ink}}", "{{paper}}", "{{accent}}", "{{water}}"]
            .into_iter()
            .zip(self.colors())
        {
            if value.contains(name) {
                *value = value.replace(name, paint);
            }
        }
    }
    pub(super) fn colors(self) -> [&'static str; 4] {
        match self {
            Self::Coastal => ["#113956", "#FFF3D4", "#FC6948", "#319CBA"],
            Self::Storybook => ["#46305E", "#FFF1BC", "#F48564", "#618E82"],
            Self::Noir => ["#141B30", "#EEE8D5", "#DA424B", "#647D97"],
        }
    }
}

pub(super) fn prepare(story: &mut Story) -> Result<()> {
    if let Some(palette) = story.illustration {
        for actor in &mut story.characters {
            if let Some(style) = &mut actor.human {
                style.apply_palette(palette);
            }
        }
    }
    for art in &mut story.art {
        if let Some(svg) = &mut art.svg {
            if !svg.contains("{{") {
                continue;
            }
            let palette = story
                .illustration
                .context("SVG palette tokens require illustration")?;
            palette.resolve(svg);
            // Distinct palettes must coexist in Studio's undo history.
            let key = format!(
                "Paint_{}",
                &aiv_container::hash(format!("{}:{svg}", art.id).as_bytes())[..32]
            );
            ensure!(
                story.painted.insert(art.id.clone(), key).is_none(),
                "duplicate artwork {}",
                art.id
            );
            ensure!(
                !svg.contains("{{"),
                "art {}: unknown illustration color",
                art.id
            );
        }
    }
    Ok(())
}
