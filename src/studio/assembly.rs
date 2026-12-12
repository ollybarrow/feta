//! Read only meshes the kernel has accepted. Never auto-prefix measured names.
use super::{
    design::Team, focal::FrozenFocals, options::Options, registration::FrozenRegistration,
};
use feta::{
    model::Scene,
    operations::{self, Fault, MAX_SCENE_BYTES},
    session::{MAX_PARTS, MAX_VERTICES},
};
use std::{collections::HashMap, fs, path::Path};

pub(super) struct Component {
    scene: Scene,
    bytes: usize,
    vertices: usize,
}

impl Component {
    pub(super) fn load(
        opts: &Options,
        dir: &Path,
        attempt: &Path,
        index: usize,
    ) -> Result<Self, Fault> {
        let file = dir.join("scene.json");
        if !fs::symlink_metadata(&file)?.is_file() {
            return Err("expected a regular scene.json in this component".into());
        }
        let session = operations::read_scene(&file)?;
        let scene = session.scene();
        if scene.parts.is_empty() {
            return Err("component must contain at least one visible part".into());
        }
        if index == 0 {
            FrozenRegistration::capture(dir, attempt, &opts.references)?;
            FrozenFocals::capture(dir, attempt)?;
            let camera = dir.join("camera.json");
            if camera.try_exists()? {
                if fs::metadata(&camera)?.len() > 65536 {
                    return Err("camera.json must fit in 64 KiB".into());
                }
                feta::inspect::validate_camera(&camera)?;
            }
        }
        let bytes = serde_json::to_vec(&scene.parts)?.len();
        let meshes = session.meshes();
        // Exercise the same exporter as the joined model so a failed part is retried here.
        feta::glb::packed(&meshes)?;
        let vertices = meshes.iter().map(|m| m.positions.len()).sum();
        Ok(Self {
            scene,
            bytes,
            vertices,
        })
    }
}

// Let components use spare capacity from their peers. If the combined model cannot
// fit, return precise instructions to the jobs that exceeded their share.
pub(super) fn conflicts(team: &Team, all: &[&Component]) -> Result<Vec<Vec<String>>, Fault> {
    let mut owners = HashMap::new();
    let mut issues = vec![Vec::new(); all.len()];
    let empty = Scene {
        version: 1,
        name: team.name.clone(),
        parts: vec![],
    };
    let mut overhead = serde_json::to_vec(&empty)?.len();
    for (i, part) in all.iter().enumerate() {
        for p in &part.scene.parts {
            let first = *owners.entry(&p.name).or_insert(i);
            if first != i && issues[i].len() < 8 {
                issues[i].push(format!(
                    "Duplicate name {:?} already used by {}. Keep measured names with the assigned owner. Rename conflicting trim with your job ID.", p.name,team.jobs[first].id
                ));
            }
        }
    }
    // Subtract the array brackets and add commas between adjacent part lists.
    overhead -= all.len() + 1;
    let parts: usize = all.iter().map(|c| c.scene.parts.len()).sum();
    let vertices: usize = all.iter().map(|c| c.vertices).sum();
    let bytes = overhead + all.iter().map(|c| c.bytes).sum::<usize>();
    for (i, c) in all.iter().enumerate() {
        let budget = team.budget(i);
        if parts > MAX_PARTS && c.scene.parts.len() > budget.parts {
            issues[i].push(format!("Combined model has {parts} parts. Reduce this component from {} to at most {} parts by grouping unmeasured details.",c.scene.parts.len(),budget.parts));
        }
        if bytes > MAX_SCENE_BYTES as usize && c.bytes > budget.bytes.saturating_sub(overhead) {
            issues[i].push(format!("Combined scene is {bytes} bytes. Reduce this component from {} to at most {} compact bytes. Simplify dense data without losing visible features.",c.bytes,budget.bytes-overhead));
        }
        if vertices > MAX_VERTICES && c.vertices > budget.vertices {
            issues[i].push(format!("Combined model has {vertices} vertices. Reduce this component to at most {} vertices.",budget.vertices));
        }
    }
    Ok(issues)
}

pub(super) fn join(team: &Team, all: Vec<Component>, source: &Path) -> Result<(), Fault> {
    let scene = Scene {
        version: 1,
        name: team.name.clone(),
        parts: all.into_iter().flat_map(|c| c.scene.parts).collect(),
    };
    let bytes = serde_json::to_vec(&scene)?;
    if bytes.len() > MAX_SCENE_BYTES as usize {
        return Err("assembled scene exceeds 8 MiB".into());
    }
    fs::write(source.join("scene.json"), bytes)?;
    let owner = source.join("components").join(&team.jobs[0].id);
    for name in ["registration.json", "camera.json"] {
        let input = owner.join(name);
        if input.try_exists()? {
            fs::copy(input, source.join(name))?;
        }
    }
    fs::write(source.join("REBUILD.md"), REBUILD)?;
    Ok(())
}

const REBUILD: &str = r#"# Rebuilding the assembled model

Use the Feta executable from this checkout on PATH. Run these commands from this directory.

```sh
feta build scene.json -o rebuilt.glb
feta audit rebuilt.glb .studio-inputs/measurements.json
feta render rebuilt.glb -o rebuilt-views
```

The default GLB uses meshopt compression. If a viewer lacks support, use `feta build scene.json --standard -o standard.glb` for a separate compatible copy.

The editable scene.json contains all geometry and surface maps. Use it for the final revision. The components folder contains each modeler's input to the first assembly in team.json order. Later integration repairs may change the combined scene directly. Keep edits in the canonical scene when regenerating a component. If present, pass --camera camera.json to render for the artist's orientation.
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn team() -> Team {
        serde_json::from_value(json!({
            "name":"Table", "interfaces":"Top and base join at Y = 0.7",
            "jobs":[{"id":"top","brief":"Top"},{"id":"base","brief":"Base"}]
        }))
        .unwrap()
    }

    fn component(prefix: &str, count: usize, vertices: usize) -> Component {
        let parts: Vec<_> = (0..count)
            .map(|i| {
                json!({
                    "name": format!("{prefix}.{i}"),
                    "shape":{"type":"box","center":[0,0,0],"size":[1,1,1]}
                })
            })
            .collect();
        let scene: Scene = serde_json::from_value(json!({
            "version":1,"name":prefix,"parts":parts
        }))
        .unwrap();
        Component {
            bytes: serde_json::to_vec(&scene.parts).unwrap().len(),
            scene,
            vertices,
        }
    }

    #[test]
    fn borrow_capacity_then_identify_each_overrun() {
        let team = team();
        let top = component("top", MAX_PARTS - 1, 12);
        let base = component("base", 1, MAX_VERTICES - 12);
        let ok = conflicts(&team, &[&top, &base]).unwrap();
        assert!(ok.iter().all(Vec::is_empty));
        let larger = component("base", 2, MAX_VERTICES - 11);
        let issues = conflicts(&team, &[&top, &larger]).unwrap();
        assert_eq!((issues[0].len(), issues[1].len()), (1, 1));
        assert!(issues[0][0].contains("parts"));
        assert!(issues[1][0].contains("vertices"));
    }

    #[test]
    fn compact_byte_limit_includes_array_separator_and_header() {
        let team = team();
        let mut top = component("top", 1, 12);
        let base = component("base", 1, 12);
        let mut joined = top.scene.clone();
        joined.name.clone_from(&team.name);
        joined.parts.extend(base.scene.parts.clone());
        top.bytes += MAX_SCENE_BYTES as usize - serde_json::to_vec(&joined).unwrap().len();
        let ok = conflicts(&team, &[&top, &base]).unwrap();
        assert!(ok.iter().all(Vec::is_empty));
        top.bytes += 1;
        let issues = conflicts(&team, &[&top, &base]).unwrap();
        assert!(issues[0][0].contains("bytes"));
        assert!(issues[1].is_empty());
    }
}
