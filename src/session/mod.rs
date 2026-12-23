mod edit;
#[cfg(test)]
mod tests;

use crate::model::{self, Mesh, Part, Scene};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashMap;

pub const MAX_PARTS: usize = 512;
pub const MAX_VERTICES: usize = 1_000_000;

#[derive(Clone, Serialize)]
pub struct Stats {
    name: String,
    vertices: usize,
    triangles: usize,
    min: [f32; 3],
    max: [f32; 3],
}

#[derive(Clone)]
struct Entry {
    source: Part,
    mesh: Mesh,
    stats: Stats,
}

pub struct Session {
    name: String,
    pub revision: u64,
    pub(crate) journal: crate::operations::Journal,
    entries: Vec<Entry>,
    indices: HashMap<String, usize>,
    vertices: usize,
    triangles: usize,
}

impl Default for Session {
    fn default() -> Self {
        Self {
            name: "Untitled".into(),
            revision: 0,
            journal: Default::default(),
            entries: Vec::new(),
            indices: HashMap::new(),
            vertices: 0,
            triangles: 0,
        }
    }
}

impl Session {
    // Trial recipes can reuse validated meshes. History and revision state
    // belong to the caller and never to an isolated working copy.
    pub(crate) fn working_copy(&self) -> Self {
        Self {
            name: self.name.clone(),
            entries: self.entries.clone(),
            indices: self.indices.clone(),
            vertices: self.vertices,
            triangles: self.triangles,
            revision: 1,
            journal: Default::default(),
        }
    }

    pub fn load(&mut self, scene: Scene) -> Result<(), String> {
        if scene.version != 1 || !model::valid_name(&scene.name) {
            return Err("scene requires version 1 and a valid name".into());
        }
        if scene.parts.len() > MAX_PARTS {
            return Err(format!("scene limit is {MAX_PARTS} parts"));
        }
        let mut next = Self {
            name: scene.name,
            ..Self::default()
        };
        for part in scene.parts {
            if next.indices.contains_key(&part.name) {
                return Err(format!("duplicate part {:?}", part.name));
            }
            next.put(part)?;
        }
        next.revision = self.revision + 1;
        *self = next;
        Ok(())
    }

    pub fn put(&mut self, part: Part) -> Result<Stats, String> {
        if !model::valid_name(&part.name) {
            return Err("invalid part name".into());
        }
        let index = self.indices.get(&part.name).copied();
        if index.is_none() && self.entries.len() == MAX_PARTS {
            return Err(format!("scene limit is {MAX_PARTS} parts"));
        }
        let mesh = model::generate(&part).map_err(|e| format!("part {:?}: {e}", part.name))?;
        let first = *mesh.positions.first().ok_or("part has no vertices")?;
        let mut stats = Stats {
            name: part.name.clone(),
            vertices: mesh.positions.len(),
            triangles: mesh.indices.len() / 3,
            min: first,
            max: first,
        };
        for vertex in &mesh.positions {
            for (axis, &v) in vertex.iter().enumerate() {
                stats.min[axis] = stats.min[axis].min(v);
                stats.max[axis] = stats.max[axis].max(v);
            }
        }
        let old = index.map(|i| &self.entries[i].stats);
        let vertices = self.vertices - old.map_or(0, |s| s.vertices) + stats.vertices;
        if vertices > MAX_VERTICES {
            return Err(format!("scene limit is {MAX_VERTICES} vertices"));
        }
        self.triangles = self.triangles - old.map_or(0, |s| s.triangles) + stats.triangles;
        self.vertices = vertices;
        let entry = Entry {
            source: part,
            mesh,
            stats: stats.clone(),
        };
        if let Some(i) = index {
            self.entries[i] = entry;
        } else {
            self.indices.insert(stats.name.clone(), self.entries.len());
            self.entries.push(entry);
        }
        self.revision += 1;
        Ok(stats)
    }

    pub fn remove(&mut self, name: &str) -> Result<(), String> {
        let index = self
            .indices
            .remove(name)
            .ok_or_else(|| format!("unknown part {name:?}"))?;
        let removed = self.entries.remove(index);
        for (i, entry) in self.entries.iter().enumerate().skip(index) {
            *self
                .indices
                .get_mut(&entry.source.name)
                .expect("stored part index") = i;
        }
        self.vertices -= removed.stats.vertices;
        self.triangles -= removed.stats.triangles;
        self.revision += 1;
        Ok(())
    }

    pub fn summary(&self) -> Value {
        json!({"name":self.name,"parts":self.entries.len(),"vertices":self.vertices,
               "triangles":self.triangles,"revision":self.revision})
    }

    pub fn inspect(&self, name: Option<&str>) -> Result<Value, String> {
        if let Some(name) = name {
            let i = self
                .indices
                .get(name)
                .ok_or_else(|| format!("unknown part {name:?}"))?;
            let e = &self.entries[*i];
            return Ok(json!({"source":e.source,"mesh":e.stats,"revision":self.revision}));
        }
        let mut result = self.summary();
        result["meshes"] = json!(self.entries.iter().map(|e| &e.stats).collect::<Vec<_>>());
        Ok(result)
    }

    pub(crate) fn part(&self, name: &str) -> Option<&Part> {
        self.indices.get(name).map(|&i| &self.entries[i].source)
    }

    pub fn meshes(&self) -> Vec<&Mesh> {
        self.entries.iter().map(|e| &e.mesh).collect()
    }

    pub fn scene(&self) -> Scene {
        Scene {
            name: self.name.clone(),
            version: 1,
            parts: self.entries.iter().map(|e| e.source.clone()).collect(),
        }
    }
}
