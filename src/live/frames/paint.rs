use super::{files, Frame, Paint, COLORS};
use feta::{
    inspect::{import, recover},
    model::{Scene, Shape},
    session::MAX_PARTS,
};
use std::collections::{HashMap, HashSet};

pub(super) fn matches(selector: &str, name: &str) -> bool {
    let key = selector.trim_matches('*');
    match (selector.starts_with('*'), selector.ends_with('*')) {
        (true, true) => name.contains(key),
        (true, false) => name.ends_with(key),
        (false, true) => name.starts_with(key),
        (false, false) => name == key,
    }
}

// Only link literal names in reviewer prose. Don't infer geometry from a
// sentence like "the wheels seem too far apart" without named parts.
fn mentions(issue: &str, name: &str) -> bool {
    let boundary = |c: char| !c.is_alphanumeric() && !matches!(c, '_' | '-' | '.' | '/');
    issue.match_indices(name).any(|(i, _)| {
        let after = &issue[i + name.len()..];
        // A terminal full stop may end a sentence or continue a qualified name.
        let after = after.strip_prefix('.').unwrap_or(after);
        issue[..i].chars().next_back().is_none_or(boundary)
            && after.chars().next().is_none_or(boundary)
    })
}

fn solid(shape: &mut Shape) -> Result<(), String> {
    if let Shape::MeshBuffer(buffer) = shape {
        if buffer.colors {
            *shape = Shape::Mesh(buffer.expand()?);
        }
    }
    match shape {
        Shape::Mesh(mesh) => mesh.colors = None,
        Shape::RadialPattern(pattern) => solid(&mut pattern.shape)?,
        _ => {}
    }
    Ok(())
}

impl Frame {
    fn assembled(&self) -> Result<Scene, String> {
        if let Some(scene) = &self.scene {
            return scene.read();
        }
        if let Some(path) = &self.glb {
            let model = import::glb(&files::bytes(path, 256 << 20)?)?;
            return Ok(Scene {
                version: 1,
                name: self.label.clone(),
                parts: recover::parts(&model)?,
            });
        }
        if !self.id.starts_with("components/") {
            return Err(self.issues.join("\n"));
        }
        let mut scene = Scene {
            version: 1,
            name: self.name.clone(),
            parts: vec![],
        };
        for (_, component) in &self.components {
            scene.parts.extend(component.read()?.parts);
        }
        if scene.parts.len() > MAX_PARTS {
            return Err("The assembly exceeds Studio's part budget".into());
        }
        let mut names = HashSet::new();
        for part in &scene.parts {
            if !names.insert(&part.name) {
                return Err(format!("Conflicting part name {:?}", part.name));
            }
        }
        Ok(scene)
    }

    // Only exact component names carry ownership into later revisions.
    // A repair can add new parts under an existing component's prefix.
    pub(crate) fn owner_map(&self) -> Result<HashMap<String, usize>, String> {
        let mut owners = HashMap::new();
        for (index, component) in &self.components {
            for part in component.read()?.parts {
                owners.insert(part.name, *index);
            }
        }
        Ok(owners)
    }

    pub fn scene(&self, paint: Paint) -> Result<Scene, String> {
        let mut scene = self.assembled()?;
        if paint == Paint::Original {
            return Ok(scene);
        }
        let owners = if paint == Paint::Owners {
            self.owner_map()?
        } else {
            HashMap::new()
        };
        for part in &mut scene.parts {
            let name = &part.name;
            let color = match &paint {
                Paint::Owners => owners.get(name).map(|i| COLORS[i % COLORS.len()]),
                Paint::Select(s) if matches(s, name) => Some([255, 175, 47]),
                Paint::Defects
                    if self.defects.iter().any(|s| matches(s, name))
                        || self.issues.iter().any(|issue| mentions(issue, name)) =>
                {
                    Some([234, 66, 64])
                }
                Paint::Defects if self.repaired.contains(name) => Some([255, 175, 47]),
                _ => None,
            };
            let [r, g, b] = color.unwrap_or([161, 171, 184]);
            part.color = Some(format!("#{r:02x}{g:02x}{b:02x}"));
            part.material = None;
            solid(&mut part.shape)?;
        }
        Ok(scene)
    }
}
