use super::{
    topology::{area2, edges},
    P,
};
use crate::model::caps::turn;
use std::collections::HashSet;

// Earcut can skip collinear bridge vertices. A cap with the right area
// can still leave an unpaired edge where it joins a side wall.
fn checked(rings: &[Vec<P>], points: &[P], indices: &[usize]) -> Option<Vec<[u32; 3]>> {
    let count = points.len() + 2 * (rings.len() - 1) - 2;
    if indices.len() != 3 * count {
        return None;
    }
    let mut triangles = Vec::with_capacity(count);
    let mut directed = HashSet::with_capacity(indices.len());
    let mut area = 0.;
    for face in indices.as_chunks::<3>().0 {
        let [a, b, c] = face.map(|i| points[i]);
        let signed = turn(a, b, c);
        if signed == 0. {
            return None;
        }
        area += signed.abs();
        let mut tri = *face;
        if signed < 0. {
            tri.swap(1, 2);
        }
        for edge in edges(&tri) {
            if !directed.insert(edge) {
                return None;
            }
        }
        triangles.push(tri.map(|x| x as u32));
    }
    let mut offset = 0;
    for ring in rings {
        for i in 0..ring.len() {
            let edge = (offset + i, offset + (i + 1) % ring.len());
            if !directed.remove(&edge) {
                return None;
            }
        }
        offset += ring.len();
    }
    if directed.iter().any(|&(a, b)| !directed.contains(&(b, a))) {
        return None;
    }
    let expected = rings.iter().map(|r| area2(r)).sum::<f64>();
    ((area - expected).abs() <= 1e-8 * expected).then_some(triangles)
}

pub(super) fn caps(rings: &[Vec<P>]) -> Result<Vec<[u32; 3]>, String> {
    let mut starts = Vec::new();
    let mut points = rings[0].clone();
    for hole in &rings[1..] {
        starts.push(points.len());
        points.extend_from_slice(hole);
    }
    // A rotation and uniform scale change the horizontal bridge search
    // for aligned hole patterns without moving any actual mesh vertices.
    for slope in [0., 2., -3., 5.] {
        let flat: Vec<_> = points
            .iter()
            .flat_map(|&[x, y]| [x - slope * y, y + slope * x])
            .collect();
        if let Ok(indices) = earcutr::earcut(&flat, &starts, 2) {
            if let Some(triangles) = checked(rings, &points, &indices) {
                return Ok(triangles);
            }
        }
    }
    Err("cannot triangulate profile with all boundary edges intact".into())
}
