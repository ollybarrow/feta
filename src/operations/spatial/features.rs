use super::{area_vector, arg, length, optional, page_limit, part, Fault, Geometry, Mesh, V};
use crate::{
    collision::Collider,
    model::{
        math::{add, dot, scale, sub, unit},
        Sets,
    },
};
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

#[derive(Default, Clone)]
struct Patch {
    vector: V,
    area: f64,
    moment: V,
    triangles: usize,
}

pub(super) fn query(mesh: &Mesh, args: &Value) -> Result<Value, Fault> {
    let kind: String = optional(args, "kind", "faces".to_owned())?;
    let offset: usize = optional(args, "offset", 0)?;
    let limit = page_limit(args)?;
    let min_area = optional(args, "minAreaM2", 0.)?;
    let angle: f64 = optional(args, "maxAngleDeg", 1.)?;
    let normal = args
        .get("normal")
        .map(|_| {
            arg(args, "normal")
                .and_then(|v| unit(v).ok_or_else(|| Fault::from("normal must be nonzero")))
        })
        .transpose()?;
    if min_area < 0.
        || !(0.0..=180.).contains(&angle)
        || (args.get("maxAngleDeg").is_some() && normal.is_none())
    {
        return Err(
            "use a nonnegative minAreaM2 and supply normal with maxAngleDeg in 0..180".into(),
        );
    }
    if kind != "faces" && (kind != "edges" || normal.is_some() || args.get("minAreaM2").is_some()) {
        return Err("choose faces or edges. Only faces support area and normal filters".into());
    }
    let data = Features::build(mesh)?;
    let mut rows = vec![];
    let mut count = 0;
    if kind == "edges" {
        count = data.edges.len();
        for &edge in data.edges.iter().skip(offset).take(limit) {
            let [a, b] = edge.map(|i| data.geo.points[i as usize]);
            rows.push(json!({"id":edge_id(edge),"endpoints":[a,b],"length":length(sub(b,a))}));
        }
    } else {
        let mut faces = vec![Patch::default(); data.patches.len()];
        for (&id, &tri) in data.patches.iter().zip(&data.geo.faces) {
            let p = data.geo.vertices(tri);
            let v = area_vector(p);
            let w = length(v);
            let face = &mut faces[id as usize];
            face.triangles += 1;
            face.vector = add(face.vector, v);
            face.area += w;
            face.moment = add(face.moment, scale(add(add(p[0], p[1]), p[2]), w / 3.));
        }
        let cosine = angle.to_radians().cos();
        for (id, face) in faces.iter().enumerate() {
            if face.triangles == 0 || face.area < min_area {
                continue;
            }
            let n = unit(face.vector).ok_or("invalid patch normal")?;
            if normal.is_some_and(|v| dot(v, n) < cosine - 1e-12) {
                continue;
            }
            if count >= offset && rows.len() < limit {
                rows.push(
                    json!({"id":face_id(id as u32),"normal":n,"areaM2":face.area,
                    "centroid":scale(face.moment,face.area.recip()),"triangles":face.triangles}),
                );
            }
            count += 1;
        }
    }
    let next = offset.saturating_add(rows.len());
    Ok(
        json!({"part":mesh.name,"units":"m","count":count,"nextOffset":(next<count).then_some(next),kind:rows}),
    )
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
