use super::{inventory::Item, paper::measure, Color};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Plan {
    pub title: String,
    pub parts: String,
    pub source: String,
    pub heading: Option<String>,
    pub item_column: Option<String>,
    pub quantity_column: Option<String>,
    #[serde(default)]
    pub members: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pub colors: BTreeMap<String, String>,
    pub steps: Vec<Step>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Step {
    pub title: String,
    #[serde(default)]
    pub tools: Vec<String>,
    pub warning: Option<String>,
    pub panels: Vec<Panel>,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Panel {
    pub caption: String,
    #[serde(default)]
    pub install: Vec<String>,
    #[serde(default)]
    pub focus: Vec<String>,
    #[serde(default)]
    pub offset_mm: [f32; 3],
    pub view: Option<[f32; 3]>,
    #[serde(default)]
    pub wide: bool,
}

pub(super) fn label(s: &str) -> Result<(), String> {
    if s.trim().is_empty() || s.chars().any(char::is_control) || s.len() > 256 {
        return Err("expected a single non-empty line up to 256 bytes".into());
    }
    Ok(())
}

impl Plan {
    pub fn validate(&self, items: &mut [Item]) -> Result<(), String> {
        label(&self.title)?;
        if !(1..=32).contains(&self.steps.len()) || measure(&self.title, 48, true) > 1080 {
            return Err("shorten the guide title and supply 1 to 32 steps".into());
        }
        let mut installed = BTreeSet::new();
        for (i, step) in self.steps.iter().enumerate() {
            let n = i + 1;
            label(&step.title)?;
            if !(1..=64).contains(&step.panels.len()) || measure(&step.title, 54, true) > 930 {
                return Err(format!(
                    "step {n}: shorten the title and supply 1 to 64 panels"
                ));
            }
            if let Some(w) = &step.warning {
                label(w)?;
                if measure(w, 34, true) > 1020 {
                    return Err(format!("step {n}: shorten the warning"));
                }
            }
            let mut used = BTreeSet::new();
            for tool in &step.tools {
                if !items.iter().any(|it| it.tool() && &it.item == tool)
                    || !used.insert(tool.clone())
                {
                    return Err(format!("step {n}: unknown or repeated tool {tool:?}"));
                }
            }
            for (j, p) in step.panels.iter().enumerate() {
                let at = format!("step {n}, panel {}", j + 1);
                label(&p.caption)?;
                if p.caption.split_whitespace().count() > 10 {
                    return Err(format!("{at}: caption exceeds 10 words"));
                }
                if p.install.is_empty() && (p.focus.is_empty() || p.offset_mm != [0.; 3]) {
                    return Err(format!(
                        "{at}: use focus to highlight installed parts, offsetMm only with install"
                    ));
                }
                if p.offset_mm.iter().any(|x| !x.is_finite() || x.abs() > 1e8) {
                    return Err(format!("{at}: invalid offsetMm"));
                }
                let mut active = BTreeSet::new();
                for name in &p.focus {
                    if !installed.contains(name) || !active.insert(name) {
                        return Err(format!(
                            "{at}: focus needs an already installed part, once: {name}"
                        ));
                    }
                }
                for name in &p.install {
                    if !installed.insert(name) {
                        return Err(format!("{at}: already installed {name}"));
                    }
                    let it = items
                        .iter()
                        .find(|it| !it.tool() && it.members.contains(name))
                        .ok_or_else(|| format!("{at}: {name} is missing from the parts list"))?;
                    used.insert(it.item.clone());
                }
            }
            if used.len() > 12 {
                return Err(format!(
                    "step {n}: split into steps with at most 12 items and tools each"
                ));
            }
            for it in &mut *items {
                if used.contains(&it.item)
                    || step
                        .panels
                        .iter()
                        .any(|p| p.focus.iter().any(|m| it.members.contains(m)))
                {
                    it.steps.push(n);
                }
            }
        }
        for it in items {
            if it.tool() && it.steps.is_empty() {
                return Err(format!("unused tool: {}", it.item));
            }
            if !it.tool() {
                for name in &it.members {
                    if !installed.contains(name) {
                        return Err(format!("not installed: {name}"));
                    }
                }
            }
        }
        Ok(())
    }
}

pub(super) fn color(hex: &str) -> Result<Color, String> {
    if hex.len() != 7 || !hex.starts_with('#') || !hex.is_ascii() {
        return Err(format!("expected #RRGGBB, got {hex:?}"));
    }
    let mut out = [0; 3];
    for (i, x) in out.iter_mut().enumerate() {
        *x = u8::from_str_radix(&hex[1 + 2 * i..3 + 2 * i], 16)
            .map_err(|_| format!("invalid colour {hex:?}"))?;
    }
    Ok(out)
}
