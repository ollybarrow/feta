mod query;

use super::{area_vector, arg, part, Fault, Geometry, Mesh};
use crate::{
    collision::Collider,
    model::{
        math::{dot, sub, unit},
        Sets,
    },
};
pub(super) use query::query;
use serde_json::{json, Value};

// The lowest triangle index represents a connected planar patch. Sorted
// endpoint indices identify seam-welded edges independently of filters.
struct Features {
    geo: Geometry,
    patches: Vec<u32>,
    edges: Vec<[u32; 2]>,
}

fn face_id(i: u32) -> String {
    format!("f{i}")
}
fn edge_id([a, b]: [u32; 2]) -> String {
    format!("e{a}-{b}")
}

impl Features {
    fn build(m: &Mesh) -> Result<Self, Fault> {
        let n = m.indices.len() / 3;
        if n > 300_000 {
            return Err(
                "query_faces supports up to 300000 triangles per part. Simplify this mesh first"
                    .into(),
            );
        }
        let geo = Geometry::new(m);
        let mut half = Vec::with_capacity(3 * n);
        let mut normals = Vec::with_capacity(n);
        for (i, &tri) in geo.faces.iter().enumerate() {
            normals.push(unit(area_vector(geo.vertices(tri))).ok_or("degenerate triangle")?);
            for j in 0..3 {
                let (a, b) = (tri[j], tri[(j + 1) % 3]);
                half.push(([a.min(b), a.max(b)], i as u32));
            }
        }
        half.sort_unstable();
        let mut groups = Sets::new(n);
        let mut edges = vec![];
        for entries in half.chunk_by(|a, b| a.0 == b.0) {
            if let &[(_, a), (_, b)] = entries {
                // Merge only neighbours facing in essentially the same direction.
                if dot(normals[a as usize], normals[b as usize]) >= 1. - 1e-10 {
                    groups.join(a, b);
                    continue;
                }
            }
            edges.push(entries[0].0);
        }
        let patches = (0..n).map(|i| groups.root(i as u32)).collect();
        Ok(Self {
            geo,
            patches,
            edges,
        })
    }

    fn select(&self, id: &str) -> Result<Mesh, Fault> {
        let mut mesh = Mesh::default();
        if let Some(suffix) = id.strip_prefix('f') {
            let index = suffix
                .parse::<u32>()
                .ok()
                .filter(|&i| self.patches.get(i as usize) == Some(&i) && face_id(i) == id);
            if let Some(index) = index {
                mesh.positions = self
                    .geo
                    .points
                    .iter()
                    .map(|p| p.map(|x| x as f32))
                    .collect();
                for (&patch, &tri) in self.patches.iter().zip(&self.geo.faces) {
                    if patch == index {
                        mesh.indices.extend(tri);
                    }
                }
                return Ok(mesh);
            }
        } else if id.starts_with('e') {
            if let Some(edge) = self.edges.iter().find(|&&e| edge_id(e) == id) {
                // Collider's edge tests support a triangle collapsed to a segment.
                mesh.positions = edge
                    .iter()
                    .map(|&i| self.geo.points[i as usize].map(|x| x as f32))
                    .collect();
                mesh.indices = vec![0, 1, 1];
                return Ok(mesh);
            }
        }
        Err(
            format!("unknown feature {id:?}. Refresh query_faces for this part and revision")
                .into(),
        )
    }
}

pub(super) fn measure(meshes: &[&Mesh], args: &Value) -> Result<Value, Fault> {
    let select = |key: &str, feature: &str| -> Result<(Collider, usize), Fault> {
        let mesh = part(meshes, &arg::<String>(args, key)?)?;
        let selection;
        let mesh = if args.get(feature).is_some() {
            let id: String = arg(args, feature)?;
            selection = Features::build(mesh)?.select(&id)?;
            &selection
        } else {
            mesh
        };
        let count = mesh.indices.len() / 3;
        if count > 2_000_000 {
            return Err("select a surface with at most 2000000 triangles".into());
        }
        Ok((Collider::new(mesh), count))
    };
    let (a, na) = select("a", "featureA")?;
    let (b, nb) = select("b", "featureB")?;
    if na.saturating_mul(nb) > super::space::MAX_PAIR_TESTS {
        return Err(
            "surface pair exceeds measurement budget. Select a face or simplify a part".into(),
        );
    }
    let a = a.posed(std::convert::identity);
    let b = b.posed(std::convert::identity);
    let hit = a
        .closest(&b, f64::INFINITY)
        .ok_or("no measurable surface")?;
    Ok(json!({"units":"m","distance":hit.distance,"points":[hit.a,hit.b],"delta":sub(hit.b,hit.a)}))
}
