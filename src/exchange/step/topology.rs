//! Recover shell connectivity lost at hard normals and texture seams.
use crate::model::{
    math::{cross, dot, sub, V},
    Mesh,
};
use std::collections::HashMap;

pub(super) struct Shell {
    pub faces: Vec<[u32; 3]>,
    pub closed: bool,
}

pub(super) struct Part {
    pub points: Vec<V>,
    pub shells: Vec<Shell>,
}

pub(super) fn sew(mesh: &Mesh) -> Result<Part, String> {
    // Weld only identical positions in this part. A tolerance could erase a
    // real gap or collapse narrow triangles. Canonicalize signed zero.
    let mut points = Vec::new();
    let mut ids = HashMap::new();
    let mut faces = Vec::with_capacity(mesh.indices.len() / 3);
    for tri in mesh.indices.as_chunks::<3>().0 {
        let face = tri.map(|v| {
            let p = mesh.positions[v as usize];
            let key = p.map(|x| if x == 0. { 0 } else { x.to_bits() });
            *ids.entry(key).or_insert_with(|| {
                points.push(p.map(|x| f64::from(x) * 1000.));
                points.len() as u32 - 1
            })
        });
        let [a, b, c] = face.map(|v| points[v as usize]);
        if cross(sub(b, a), sub(c, a)) == [0.; 3] {
            return Err(format!("degenerate STEP triangle {}", faces.len()));
        }
        faces.push(face);
    }
    drop(ids);

    let neighbors = adjacency(mesh, &faces)?;
    let mut shells = Vec::new();
    let mut flipped = vec![None; faces.len()];
    for start in 0..faces.len() {
        if flipped[start].is_some() {
            continue;
        }
        let mut closed = true;
        let mut component = Vec::new();
        let mut stack = vec![(start, false)];
        flipped[start] = Some(false);
        while let Some((i, flip)) = stack.pop() {
            let mut face = faces[i];
            if flip {
                face.swap(1, 2);
            }
            component.push(face);
            for edge in neighbors[i] {
                let Some((next, opposite)) = edge else {
                    closed = false;
                    continue;
                };
                let required = flip ^ opposite;
                match flipped[next] {
                    Some(f) if f != required => return Err("non-orientable STEP shell".into()),
                    Some(_) => (),
                    None => {
                        flipped[next] = Some(required);
                        stack.push((next, required));
                    }
                }
            }
        }
        if closed {
            // Signed volume relative to a nearby origin avoids cancellation
            // for small parts far from world zero. Solid normals point out.
            let origin = points[component[0][0] as usize];
            let volume6: f64 = component
                .iter()
                .map(|face| {
                    let [a, b, c] = face.map(|v| sub(points[v as usize], origin));
                    dot(a, cross(b, c))
                })
                .sum();
            if volume6 == 0. {
                return Err("closed STEP shell encloses zero volume".into());
            }
            if volume6 < 0. {
                for f in &mut component {
                    f.swap(1, 2);
                }
            }
        }
        shells.push(Shell {
            faces: component,
            closed,
        });
    }
    Ok(Part { points, shells })
}

// Faces meeting along a line can belong to different touching solids. Close
// seams within each indexed island before joining the remaining boundaries
// across islands (for example, the six independent faces of a Feta box).
type Neighbors = [Option<(usize, bool)>; 3];

fn adjacency(mesh: &Mesh, faces: &[[u32; 3]]) -> Result<Vec<Neighbors>, String> {
    let mut islands = crate::model::Sets::new(mesh.positions.len());
    for &[a, b, c] in mesh.indices.as_chunks::<3>().0 {
        islands.join(a, b);
        islands.join(a, c);
    }
    let mut neighbors = vec![[None; 3]; faces.len()];
    for local in [true, false] {
        let mut edges = HashMap::new();
        for (i, face) in faces.iter().enumerate() {
            let island = if local {
                islands.root(mesh.indices[i * 3])
            } else {
                0
            };
            for j in 0..3 {
                if neighbors[i][j].is_some() {
                    continue;
                }
                let (a, b) = (face[j], face[(j + 1) % 3]);
                let (other, side) = *edges.entry((island, a.min(b), a.max(b))).or_insert((i, j));
                if other == i {
                    continue;
                }
                if neighbors[other][side].is_some() {
                    return Err(format!("non-manifold edge at triangle {i} has more than two faces. Use OBJ or STL for triangle meshes"));
                }
                // Adjacent faces must traverse the shared edge in opposite directions.
                let flip = faces[other][side] == a;
                neighbors[i][j] = Some((other, flip));
                neighbors[other][side] = Some((i, flip));
            }
        }
    }
    Ok(neighbors)
}
