//! Connectivity by an exact position weld. Coincident UV seam vertices
//! retain their distinct attributes and indices in the exported mesh.
use super::{Document, MAX_NODES};
use std::collections::HashMap;

struct Sets(Vec<u32>);
impl Sets {
    fn root(&mut self, mut i: u32) -> u32 {
        while self.0[i as usize] != i {
            let parent = self.0[i as usize];
            self.0[i as usize] = self.0[parent as usize];
            i = parent;
        }
        i
    }
    fn join(&mut self, a: u32, b: u32) {
        let (a, b) = (self.root(a), self.root(b));
        self.0[a.max(b) as usize] = a.min(b);
    }
}
pub struct Islands {
    pub vertices: usize,
    pub lists: Vec<Vec<u32>>,
}

pub fn components(data: &Document, mesh: usize) -> Result<Islands, String> {
    let p = &data.doc["meshes"][mesh]["primitives"];
    let [p] = p.as_array().ok_or("invalid primitive list")?.as_slice() else {
        return Err("island splitting needs one primitive per mesh".into());
    };
    if p.get("mode").is_some_and(|m| m != 4) {
        return Err("island splitting needs triangle list primitives".into());
    }
    let a = &p["attributes"]["POSITION"];
    let pos = data.accessor(a)?;
    let index = p.get("indices").map(|v| data.accessor(v)).transpose()?;
    let n = index.as_ref().map_or(pos.count, |a| a.count);
    if n == 0 || !n.is_multiple_of(3) || pos.dims != 3 || pos.count > 12_000_000 || n > 36_000_000 {
        return Err("invalid island geometry".into());
    }
    let vertices = pos.count;
    let mut sets = Sets((0..vertices as u32).collect());
    let mut welded = HashMap::new();
    for i in 0..vertices {
        let key = [0, 1, 2].map(|k| {
            let v = pos.get(i, k);
            if v == 0. {
                0
            } else {
                v.to_bits()
            }
        });
        let other = *welded.entry(key).or_insert(i as u32);
        sets.join(other, i as u32);
    }
    drop(welded);
    let mut triangles = Vec::with_capacity(n / 3);
    for i in (0..n).step_by(3) {
        let mut ids = [0; 3];
        for (k, id) in ids.iter_mut().enumerate() {
            *id = match &index {
                Some(a) => a.index(i + k)?,
                None => (i + k) as u32,
            };
            if *id as usize >= vertices {
                return Err("invalid triangle vertex".into());
            }
        }
        sets.join(ids[0], ids[1]);
        sets.join(ids[0], ids[2]);
        triangles.push(ids);
    }
    // Keep order independent of hash seeds and of which representative won.
    let mut lists = Vec::<Vec<u32>>::new();
    let mut ids = HashMap::new();
    for tri in triangles {
        let key = sets.root(tri[0]);
        let group = *ids.entry(key).or_insert_with(|| {
            lists.push(vec![]);
            lists.len() - 1
        });
        if lists.len() > MAX_NODES || vertices * lists.len() > 12_000_000 {
            return Err("island split exceeds the shared vertex or part limit".into());
        }
        lists[group].extend(tri);
    }
    Ok(Islands { vertices, lists })
}
