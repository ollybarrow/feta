//! Hidden-line removal in continuous model coordinates. Each occluding
//! triangle clips out a parameter interval on the projected edge.
use super::Segment;
use crate::model::math::{cross, dot, sub, V};

pub(super) fn visible(edges: &[[V; 2]], faces: &mut [[V; 3]]) -> Result<Vec<Segment>, String> {
    let tree = Tree::new(faces);
    let mut cuts = Vec::new();
    let mut lines = Vec::new();
    // Count both the cheap bounds tests and the more costly clips.
    let mut budget = Budget {
        bounds: 200_000_000,
        clips: 100_000_000,
    };
    for &[a, b] in edges {
        cuts.clear();
        if tree.clip([a, b], &mut cuts, &mut budget)? {
            continue;
        }
        cuts.sort_unstable_by(|a, b| a[0].total_cmp(&b[0]));
        let project = |t| {
            if t == 1. {
                return [b[0], b[1]];
            }
            std::array::from_fn(|i| a[i] + t * (b[i] - a[i]))
        };
        let mut start: f64 = 0.;
        for &[lo, hi] in cuts.iter().chain(&[[1., 1.]]) {
            if lo > start + 1e-12 {
                lines.push([project(start), project(lo)]);
                if lines.len() > 2_000_000 {
                    return Err("too many visible drawing segments".into());
                }
            }
            start = start.max(hi);
        }
    }
    Ok(lines)
}

struct Budget {
    bounds: usize,
    clips: usize,
}

struct Tree<'a> {
    min: V,
    max: V,
    faces: &'a [[V; 3]],
    children: Option<Box<[Tree<'a>; 2]>>,
}

impl<'a> Tree<'a> {
    fn new(faces: &'a mut [[V; 3]]) -> Self {
        let mut min = [f64::INFINITY; 3];
        let mut max = [f64::NEG_INFINITY; 3];
        for p in faces.iter().flatten() {
            for i in 0..3 {
                min[i] = min[i].min(p[i]);
                max[i] = max[i].max(p[i]);
            }
        }
        if faces.len() <= 8 {
            return Self {
                min,
                max,
                faces,
                children: None,
            };
        }
        let axis = usize::from(max[1] - min[1] > max[0] - min[0]);
        let mid = faces.len() / 2;
        let center = |t: &[V; 3]| t[0][axis] + t[1][axis] + t[2][axis];
        faces.select_nth_unstable_by(mid, |a, b| center(a).total_cmp(&center(b)));
        let (left, right) = faces.split_at_mut(mid);
        Self {
            min,
            max,
            faces: &[],
            children: Some(Box::new([Self::new(left), Self::new(right)])),
        }
    }

    // Stop searching as soon as one triangle hides the complete segment.
    fn clip(
        &self,
        edge @ [a, b]: [V; 2],
        cuts: &mut Vec<[f64; 2]>,
        budget: &mut Budget,
    ) -> Result<bool, String> {
        if self.max[2] <= a[2].min(b[2])
            || (0..2).any(|i| self.min[i] > a[i].max(b[i]) || self.max[i] < a[i].min(b[i]))
        {
            return Ok(false);
        }
        if let Some(children) = &self.children {
            for child in children.iter() {
                if child.clip(edge, cuts, budget)? {
                    return Ok(true);
                }
            }
        } else {
            const COMPLEX: &str = "drawing too complex, try a section or simplify the scene";
            budget.bounds = budget.bounds.checked_sub(self.faces.len()).ok_or(COMPLEX)?;
            for &face in self.faces {
                // A leaf covers several triangles. Only clip the ones that
                // can meet the projected segment and are in front of it.
                if face.iter().all(|p| p[2] <= a[2].min(b[2]))
                    || (0..2).any(|i| {
                        face.iter().all(|p| p[i] > a[i].max(b[i]))
                            || face.iter().all(|p| p[i] < a[i].min(b[i]))
                    })
                {
                    continue;
                }
                budget.clips = budget.clips.checked_sub(1).ok_or(COMPLEX)?;
                if let Some(range) = occlusion(edge, face) {
                    if range == [0., 1.] {
                        return Ok(true);
                    }
                    cuts.push(range);
                }
            }
        }
        Ok(false)
    }
}

// Intersect a parameter interval with the half-space whose signed distances
// at the original endpoints are f and g. Keep zero on projected boundaries.
fn clip([lo, hi]: &mut [f64; 2], f: f64, g: f64) -> bool {
    if f < 0. {
        if g < 0. {
            return false;
        }
        *lo = lo.max(f / (f - g));
    } else if g < 0. {
        *hi = hi.min(f / (f - g));
    }
    *lo < *hi
}

fn occlusion([a, b]: [V; 2], p @ [o, u, v]: [V; 3]) -> Option<[f64; 2]> {
    let n = cross(sub(u, o), sub(v, o));
    let sign = n[2].signum();
    let mut t = [0., 1.];
    // Require strict depth separation. In particular, an edge must never
    // disappear under the face it belongs to because of round-off.
    let depth = |q| {
        let r = sub(o, q);
        let margin = (0..3).map(|i| (n[i] * r[i]).abs()).sum::<f64>() * 1e-12;
        sign * dot(r, n) - margin
    };
    let (da, db) = (depth(a), depth(b));
    if da.max(db) <= 0. || !clip(&mut t, da, db) {
        return None;
    }
    for i in 0..3 {
        let start = p[i];
        let d = sub(p[(i + 1) % 3], start);
        let side = |q: V| sign * (d[0] * (q[1] - start[1]) - d[1] * (q[0] - start[0]));
        if !clip(&mut t, side(a), side(b)) {
            return None;
        }
    }
    Some(t)
}
