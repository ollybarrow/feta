//! Recover a tube with explicit polygonal perimeters. The triangulated
//! end faces, if present, must match the wall's boundaries point for point.
use super::rings::Hull;
use crate::model::{math::*, Mesh, Sections, Shape};

fn boundaries(h: &Hull) -> Option<Vec<Vec<usize>>> {
    let mut outgoing = vec![None; h.faces.len()];
    for (i, f) in h.faces.iter().enumerate() {
        for &(j, _) in f {
            if h.third(j, i).is_none() && outgoing[i].replace(j).is_some() {
                return None;
            }
        }
    }
    let mut loops = Vec::new();
    for i in 0..outgoing.len() {
        if outgoing[i].is_none() {
            continue;
        }
        if loops.len() >= 4 {
            return None;
        }
        let mut row = vec![];
        let mut cur = i;
        loop {
            if row.len() == 256 {
                return None;
            }
            row.push(cur);
            cur = outgoing[cur].take()?;
            if cur == i {
                break;
            }
        }
        if row.len() < 3 {
            return None;
        }
        loops.push(row);
    }
    Some(loops)
}

fn cap_matches(h: &Hull, wall: &[usize], face: &[usize]) -> bool {
    let n = wall.len();
    let Some(start) = face
        .iter()
        .position(|&i| h.vertices[i] == h.vertices[wall[0]])
    else {
        return false;
    };
    wall.iter()
        .enumerate()
        .all(|(j, &v)| h.vertices[v] == h.vertices[face[(start + n - j) % n]])
}

// Quantization can move a tilted cap off its plane. A centred area vector
// is stable when several consecutive perimeter edges are almost parallel.
pub(super) fn flatten(row: &mut [V]) -> Option<()> {
    let center = scale(
        row.iter().copied().fold([0.; 3], add),
        1. / row.len() as f64,
    );
    let mut area = [0.; 3];
    let mut extent: f64 = 0.;
    for (&a, &b) in row.iter().zip(row.iter().cycle().skip(1)) {
        let p = sub(a, center);
        extent = extent.max(dot(p, p));
        area = add(area, cross(p, sub(b, center)));
    }
    let axis = unit(area)?;
    for p in row {
        let delta = dot(axis, sub(*p, center));
        if delta * delta > extent * 1e-6 {
            return None;
        }
        *p = sub(*p, scale(axis, delta));
    }
    Some(())
}

pub(in crate::reverse) fn fit(m: &Mesh) -> Option<Shape> {
    traced(m).or_else(|| super::prism::fit(m))
}
fn traced(m: &Mesh) -> Option<Shape> {
    let count = m.positions.len();
    // A closed sweep of n columns and k layers has n(k+2) split
    // vertices and 2nk-4 triangles. Open caps shrink the discrepancy.
    if !(6..=256 * 1026).contains(&count)
        || m.indices.len() >= count * 6
        || count * 6 - m.indices.len() > 12 * (256 + 1)
    {
        return None;
    }
    let h = Hull::read(m, false)?;
    let loops = boundaries(&h)?;
    let n = loops.first()?.len();
    if !count.is_multiple_of(n) || loops.iter().any(|row| row.len() != n) {
        return None;
    }
    let (walls, caps): (Vec<_>, Vec<_>) = loops
        .into_iter()
        .partition(|r| r.iter().all(|&i| h.faces[i].len() == 3));
    let [start, end] = walls.as_slice() else {
        return None;
    };
    let rings = (count / n).checked_sub(caps.len())?;
    if !(2..=1024).contains(&rings)
        || m.indices.len() != 6 * (rings - 1) * n + 3 * (n - 2) * caps.len()
    {
        return None;
    }
    let mut cap_start = false;
    let mut cap_end = false;
    for c in caps {
        if !cap_start && cap_matches(&h, start, &c) {
            cap_start = true;
        } else if !cap_end && cap_matches(&h, end, &c) {
            cap_end = true;
        } else {
            return None;
        }
    }
    let mut sections = h.trace(start.clone(), rings, None)?;
    if cap_start {
        flatten(sections.first_mut()?)?;
    }
    if cap_end {
        flatten(sections.last_mut()?)?;
    }
    Some(Shape::SectionLoft(Sections {
        sections,
        cap_start,
        cap_end,
        flat_sides: false,
    }))
}
