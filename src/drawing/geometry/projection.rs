use super::{cross, dot, scale, sub, unit, HashMap, Mesh, View, V};

// Weld positions rather than indices. A box can store three copies of a
// corner for shading, and a lathe can have multiple UVs at its seam.
pub(super) fn project(
    mesh: &Mesh,
    view: View,
    edges: &mut Vec<[V; 2]>,
    faces: &mut Vec<[V; 3]>,
) -> Result<(), String> {
    let mut positions = Vec::new();
    let mut weld = HashMap::new();
    let indices: Vec<_> = mesh
        .positions
        .iter()
        .map(|&p| {
            let key = p.map(|x| if x == 0. { 0 } else { x.to_bits() });
            *weld.entry(key).or_insert_with(|| {
                positions.push(view.project(p));
                positions.len() - 1
            })
        })
        .collect();
    let mut incident = HashMap::<[usize; 2], (V, bool)>::new();
    for tri in mesh.indices.as_chunks::<3>().0 {
        let ids = tri.map(|i| indices[i as usize]);
        let points @ [a, b, c] = ids.map(|i| positions[i]);
        let normal = unit(cross(sub(b, a), sub(c, a)))
            .ok_or_else(|| format!("degenerate triangle in part {:?}", mesh.name))?;
        if normal[2] != 0. {
            faces.push(points);
        }
        for i in 0..3 {
            let (a, b) = (ids[i], ids[(i + 1) % 3]);
            // Orient both face normals with respect to the same edge. Opposite
            // signs in depth mean the faces project to opposite sides.
            let (key, n) = if a < b {
                ([a, b], normal)
            } else {
                ([b, a], scale(normal, -1.))
            };
            incident
                .entry(key)
                .and_modify(|(m, show)| {
                    // Keep silhouettes and sharp folds. Suppress diagonals on
                    // flats and the small changes of normal along sampled curves.
                    let silhouette = m[2] * n[2] > 0. || (m[2] == 0.) != (n[2] == 0.);
                    *show = dot(*m, n) > -30f64.to_radians().cos() || silhouette;
                })
                .or_insert((n, true));
        }
    }
    for (ids, (_, show)) in incident {
        if show {
            let pair = ids.map(|i| positions[i]);
            if pair[0][..2] != pair[1][..2] {
                edges.push(pair);
            }
        }
    }
    Ok(())
}
