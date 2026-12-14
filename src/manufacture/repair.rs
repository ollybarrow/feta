//! Conservative edits. Never cut a surface or move a point.
use super::topology::{key, Analysis, Geometry};
use crate::model::{
    self, caps,
    math::{cross, dot, sub},
    Indexed, Mesh, Part, Shape,
};
use serde::Serialize;
use std::collections::HashSet;

#[derive(Default, Serialize)]
pub(super) struct Edits {
    welded_vertices: usize,
    removed_duplicate_faces: usize,
    reversed_faces: usize,
    filled_loops: usize,
    added_faces: usize,
    skipped: Option<String>,
}

impl Edits {
    pub fn changed(&self) -> bool {
        self.welded_vertices + self.removed_duplicate_faces + self.reversed_faces + self.added_faces
            > 0
    }
}

pub(super) fn repair(source: &mut Part, mesh: &Mesh, g: &mut Geometry) -> Edits {
    let mut edits = Edits::default();
    let mut seen = HashSet::new();
    g.faces.retain(|&face| seen.insert(key(face)));
    drop(seen);
    edits.removed_duplicate_faces = mesh.indices.len() / 3 - g.faces.len();
    let info = g.analyze();
    if info.stats.manifold() && info.stats.non_orientable_components == 0 {
        edits.reversed_faces = g.orient(&info);
        if !info.boundary.is_empty() {
            let count = g.faces.len();
            if let Some((loops, repaired)) = close(g, &info.boundary) {
                edits.filled_loops = loops;
                edits.added_faces = g.faces.len() - count;
                edits.reversed_faces += g.orient(&repaired);
            } else {
                g.faces.truncate(count);
            }
        }
    }
    // A procedural box, for example, legitimately has 24 vertices. Keep its
    // editable dimensions if the only welds were normal or UV seams.
    if matches!(source.shape, Shape::Mesh(_) | Shape::MeshBuffer(_)) {
        edits.welded_vertices = mesh.positions.len() - g.points.len();
    }
    if !edits.changed() {
        return edits;
    }

    let mut candidate = source.clone();
    let result = indexed(g, mesh).and_then(|spec| {
        candidate.shape = Shape::Mesh(spec);
        model::generate(&candidate)
    });
    if let Err(reason) = result {
        return Edits {
            skipped: Some(reason),
            ..Edits::default()
        };
    }
    *source = candidate;
    edits
}

// Only add small simple planar loops on supporting planes. Require the
// entire part to close successfully with no new non-manifold or flat shells.
fn close(g: &mut Geometry, edges: &[[u32; 2]]) -> Option<(usize, Analysis)> {
    if edges.len() > 12 * 16 {
        return None;
    }
    let mut next = vec![None; g.points.len()];
    for &[a, b] in edges {
        if next[a as usize].replace(b).is_some() {
            return None;
        }
    }
    let mut loops = 0;
    for &[start, _] in edges {
        if next[start as usize].is_none() {
            continue;
        }
        loops += 1;
        if loops > 16 {
            return None;
        }
        let mut ring = Vec::new();
        let mut i = start;
        loop {
            if ring.len() == 12 {
                return None;
            }
            ring.push(i);
            i = next[i as usize].take()?;
            if i == start {
                break;
            }
        }
        if ring.len() < 3 {
            return None;
        }
        let points: Vec<_> = ring.iter().map(|&j| g.points[j as usize]).collect();
        let mut cap = Mesh::default();
        caps::append(&mut cap, &points, false).ok()?;
        let n = cap.normals[0].map(f64::from);
        let extent = points
            .iter()
            .flat_map(|&p| sub(p, points[0]))
            .map(f64::abs)
            .fold(0., f64::max);
        let epsilon = extent * 1e-6;
        let (mut pos, mut neg) = (false, false);
        for (id, &p) in g.points.iter().enumerate() {
            let d = dot(sub(p, points[0]), n);
            // Do not seal over a second nested loop or an existing vertex.
            if d.abs() <= epsilon && !ring.contains(&(id as u32)) {
                for face in cap.indices.as_chunks::<3>().0 {
                    let [a, b, c] = face.map(|v| points[v as usize]);
                    if [(a, b), (b, c), (c, a)]
                        .iter()
                        .all(|&(u, v)| dot(cross(sub(v, u), sub(p, u)), n) >= -epsilon * extent)
                    {
                        return None;
                    }
                }
            }
            pos |= d > epsilon;
            neg |= d < -epsilon;
            if pos && neg {
                return None;
            }
        }
        if !pos && !neg {
            return None;
        }
        for face in cap.indices.as_chunks::<3>().0 {
            g.faces.push(face.map(|v| ring[v as usize]));
        }
    }
    if g.faces.len() > 2_000_000 {
        return None;
    }
    let analysis = g.analyze();
    let check = &analysis.stats;
    (check.watertight() && check.non_orientable_components == 0 && check.zero_volume_shells == 0)
        .then_some((loops, analysis))
}

// Distinct texture or colour values at one position cannot be represented
// by a single indexed vertex. Preserve those parts instead of losing data.
fn indexed(g: &Geometry, mesh: &Mesh) -> Result<Indexed, String> {
    let mut representative = vec![None; g.points.len()];
    for (i, &v) in g.weld.iter().enumerate() {
        if let Some(old) = representative[v as usize].replace(i) {
            if mesh.texcoords.get(old) != mesh.texcoords.get(i)
                || mesh.colors.get(old) != mesh.colors.get(i)
            {
                return Err("kept original part to preserve UV or vertex colour seams".into());
            }
        }
    }
    let ids = representative.into_iter().flatten().collect::<Vec<_>>();
    Ok(Indexed {
        positions: g.points.clone(),
        indices: g.faces.as_flattened().to_vec(),
        normals: None,
        texcoords: (!mesh.texcoords.is_empty())
            .then(|| ids.iter().map(|&i| mesh.texcoords[i]).collect()),
        colors: (!mesh.colors.is_empty()).then(|| ids.iter().map(|&i| mesh.colors[i]).collect()),
    })
}
