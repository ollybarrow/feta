use crate::model::math::*;
use std::collections::BTreeMap;
use std::f64::consts::TAU;

pub(super) struct Rows {
    pub groups: Vec<Vec<usize>>,
    pub ids: Vec<usize>,
    pub segments: usize,
    pub epsilon: f64,
}

fn position(p: V, axis: V) -> [f64; 2] {
    let z = dot(p, axis);
    let d = sub(p, scale(axis, z));
    [z, dot(d, d).sqrt()]
}

pub(super) fn project(points: &[V], axis: V, epsilon: f64) -> Option<Rows> {
    let mut cells: BTreeMap<(i32, i32), usize> = BTreeMap::new();
    let mut centers: Vec<[f64; 2]> = vec![];
    let mut groups: Vec<Vec<usize>> = vec![];
    let mut ids = Vec::with_capacity(points.len());
    for (i, &p) in points.iter().enumerate() {
        let [z, r] = position(p, axis);
        let x = (z / epsilon).floor() as i32;
        let y = (r / epsilon).floor() as i32;
        let found = (x - 1..=x + 1).find_map(|k| {
            cells.range((k, y - 1)..=(k, y + 1)).find_map(|(_, &id)| {
                let [a, b] = centers[id];
                ((z - a).abs().max((r - b).abs()) <= epsilon).then_some(id)
            })
        });
        let id = if let Some(id) = found {
            id
        } else {
            let id = groups.len();
            if id >= 1024 || id > points.len() / 6 + 1 {
                return None;
            }
            groups.push(vec![]);
            centers.push([z, r]);
            cells.insert((x, y), id);
            id
        };
        groups[id].push(i);
        ids.push(id);
    }
    let segments = groups.iter().map(Vec::len).max()?;
    if !(6..=256).contains(&segments)
        || groups.len() < 2
        || groups
            .iter()
            .enumerate()
            .any(|(i, g)| g.len() != segments && !(g.len() == 1 && centers[i][1] <= epsilon))
    {
        return None;
    }
    Some(Rows {
        groups,
        ids,
        segments,
        epsilon,
    })
}

// Verify regular angular spacing, so e.g. a scalloped gear with several
// clusters of points on one circle cannot masquerade as a smooth turned rim.
pub(super) fn measure(points: &[V], rows: &Rows, axis: V) -> Option<Vec<[f64; 2]>> {
    let seed = if axis[0].abs() < 0.9 {
        [1., 0., 0.]
    } else {
        [0., 1., 0.]
    };
    let v = unit(cross(axis, seed))?;
    let u = cross(v, axis);
    let step = TAU / rows.segments as f64;
    let mut profile = vec![];
    let mut angles = Vec::with_capacity(rows.segments);
    for ring in &rows.groups {
        if ring.len() == 1 {
            profile.push([dot(points[ring[0]], axis), 0.]);
            continue;
        }
        let mut z = 0.;
        let mut r = 0.;
        angles.clear();
        for &id in ring {
            let p = points[id];
            angles.push(dot(p, v).atan2(dot(p, u)));
            let [a, b] = position(p, axis);
            z += a;
            r += b;
        }
        z /= ring.len() as f64;
        r /= ring.len() as f64;
        angles.sort_unstable_by(f64::total_cmp);
        let tolerance = (rows.epsilon / r).clamp(0.0001, 0.3 * step);
        for i in 0..angles.len() {
            let gap = (angles[(i + 1) % angles.len()] - angles[i]).rem_euclid(TAU);
            if (gap - step).abs() > tolerance {
                return None;
            }
        }
        profile.push([z, r]);
    }
    Some(profile)
}
