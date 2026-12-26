//! Intersect the panel with a row centreline. Exclude the full width
//! of every edge or projected triangle in the padded strip surrounding it.
use super::Point;

pub(super) fn edges(ring: &[Point]) -> impl Iterator<Item = (Point, Point)> + '_ {
    ring.iter()
        .copied()
        .zip(ring.iter().copied().cycle().skip(1))
}

fn crossing(a: Point, b: Point, y: f64) -> f64 {
    a[0] + (b[0] - a[0]) * ((y - a[1]) / (b[1] - a[1]))
}

// The extrema of a convex polygon clipped to a strip occur at an original
// vertex or an edge crossing. Also handles edge-on triangles and segments.
fn shadow(shape: &[Point], low: f64, high: f64, pad: f64) -> Option<Point> {
    let mut min = f64::INFINITY;
    let mut max = f64::NEG_INFINITY;
    let mut add = |x: f64| {
        min = min.min(x);
        max = max.max(x);
    };
    for (a, b) in edges(shape) {
        if (low..=high).contains(&a[1]) {
            add(a[0]);
        }
        for y in [low, high] {
            if (a[1] > y) != (b[1] > y) {
                add(crossing(a, b, y));
            }
        }
    }
    (max >= min).then_some([min - pad, max + pad])
}

pub(super) struct Field {
    pub edges: Vec<[Point; 2]>,
    pub shadows: Vec<[Point; 3]>,
}

impl Field {
    pub fn transpose(&mut self) {
        for p in self
            .edges
            .iter_mut()
            .flatten()
            .chain(self.shadows.iter_mut().flatten())
        {
            p.swap(0, 1);
        }
    }

    pub fn row(&self, y: f64, width: f64, pad: f64) -> Vec<Point> {
        let half = width / 2. + pad;
        let mut xs = vec![];
        let mut blocks = vec![];
        for &[a, b] in &self.edges {
            if (a[1] > y) != (b[1] > y) {
                xs.push(crossing(a, b, y));
            }
            blocks.extend(shadow(&[a, b], y - half, y + half, pad));
        }
        for tri in &self.shadows {
            blocks.extend(shadow(tri, y - half, y + half, pad));
        }
        // Even-odd fill subtracts existing holes, including holes whose
        // interiors contain the whole strip. Sweep the blockers only once.
        xs.sort_unstable_by(f64::total_cmp);
        blocks.sort_unstable_by(|a, b| a[0].total_cmp(&b[0]));
        let mut open = vec![];
        let mut i = 0;
        for pair in xs.chunks_exact(2) {
            let (mut start, end) = (pair[0], pair[1]);
            while i < blocks.len() && blocks[i][0] < end {
                let [a, b] = blocks[i];
                if a > start {
                    open.push([start, a]);
                }
                start = start.max(b);
                if b >= end {
                    break;
                }
                i += 1;
            }
            if start < end {
                open.push([start, end]);
            }
        }
        open
    }
}
