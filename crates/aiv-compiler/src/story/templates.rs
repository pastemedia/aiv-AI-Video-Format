//! Reuse typed scene layers. Values are inserted once into text only.
use super::*;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Template {
    id: String,
    background: Option<String>,
    grade: Option<aiv_ir::Grade>,
    layers: Vec<Layer>,
}
pub(super) fn text(s: &str, styled: bool) -> Result<String> {
    if !styled {
        return quoted(s);
    }
    ensure!(
        s.len() <= 4096 && !s.contains('\r') && s.split('\n').count() <= 32,
        "use up to 32 lines and 4096 bytes"
    );
    Ok(serde_json::to_string(s)?)
}
pub(super) fn expand(story: &mut Story) -> Result<()> {
    let mut ids = BTreeSet::new();
    ensure!(story.templates.len() <= 64, "maximum 64 templates");
    for t in &story.templates {
        ensure!(
            ids.insert(name(Some(&t.id), "", 0)?) && !t.layers.is_empty(),
            "duplicate or empty template {}",
            t.id
        );
    }
    let mut total = 0;
    let mut bytes = 0;
    for (i, s) in story.scenes.iter_mut().enumerate() {
        ensure!(
            s.template.is_some()
                || s.sequence.is_some()
                || s.ensemble.is_some()
                || s.choreography.is_some()
                || s.input_layers.is_some()
                || s.environment.is_some()
                || !s.carry.is_empty(),
            "scenes[{i}] requires layers or template, environment, choreography or carry"
        );
        s.layers = s.input_layers.take().unwrap_or_default();
        let Some(id) = &s.template else {
            ensure!(s.values.is_empty(), "values require a template");
            continue;
        };
        let t = story
            .templates
            .iter()
            .find(|t| t.id == *id)
            .with_context(|| format!("unknown template {id}"))?;
        total += t.layers.len();
        ensure!(total <= 4096, "template expansion exceeds 4096 layers");
        let mut used = BTreeSet::new();
        let mut layers = t.layers.clone();
        for l in &mut layers {
            let Some(source) = l.text.as_deref() else {
                continue;
            };
            let mut out = String::new();
            let mut rest = source;
            while let Some((before, tail)) = rest.split_once("{{") {
                let (key, after) = tail.split_once("}}").context("unclosed template slot")?;
                let value = s
                    .values
                    .get(key)
                    .with_context(|| format!("template {id} missing value {key}"))?;
                used.insert(key.to_owned());
                ensure!(
                    out.len() + before.len() + value.len() <= 4096,
                    "expanded text too long"
                );
                out.push_str(before);
                out.push_str(value);
                rest = after;
            }
            out.push_str(rest);
            bytes += out.len();
            ensure!(bytes <= 8 * 1024 * 1024, "expanded text budget exceeded");
            l.text = Some(out);
        }
        ensure!(
            used.len() == s.values.len(),
            "unused value for template {id}"
        );
        layers.append(&mut s.layers);
        s.layers = layers;
        if s.grade.is_none() {
            s.grade = t.grade.clone();
        }
        if s.background.is_none() {
            s.background = t.background.clone();
        }
    }
    Ok(())
}
