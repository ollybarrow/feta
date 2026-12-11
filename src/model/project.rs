//! Project planar points onto a named mesh's visible skin in an orthographic frame.
use super::{
    math::{add, cross, dot, scale, unit, valid_coord, V},
    Mesh,
};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Projection {
    pub part: String,
    #[serde(default)]
    origin: V,
    right: V,
    up: V,
    #[serde(default)]
    offset: f64,
    points: Vec<[f64; 2]>,
}

impl Projection {
    pub fn cast(&self, mesh: &Mesh) -> Result<Vec<Option<V>>, String> {
        let right = unit(self.right).ok_or("projection right must be a finite direction")?;
        let up = unit(self.up).ok_or("projection up must be a finite direction")?;
        if dot(right, up).abs() > 1e-6 {
            return Err("projection right and up must be perpendicular".into());
        }
        if self.points.len() > 32_768
            || !self
                .origin
                .into_iter()
                .chain([self.offset])
                .all(valid_coord)
            || !self.points.iter().flatten().copied().all(valid_coord)
        {
            return Err("projection requires finite coordinates and at most 32,768 points".into());
        }
        let toward = cross(right, up);
        let local: Vec<V> = mesh
            .positions
            .iter()
            .map(|p| {
                let p = super::math::sub(p.map(f64::from), self.origin);
                [dot(p, right), dot(p, up), dot(p, toward)]
            })
            .collect();
        let grid = Bands::new(&local, &mesh.indices);
        Ok(self
            .points
            .iter()
            .map(|&p| {
                let depth = grid.front(p, &local, &mesh.indices)?;
                let planar = add(self.origin, add(scale(right, p[0]), scale(up, p[1])));
                Some(add(planar, scale(toward, depth + self.offset)))
            })
            .collect())
    }
}

const BANDS: usize = 128;

struct Bands {
    start: f64,
    width: f64,
    ids: [Vec<u32>; BANDS],
    broad: Vec<u32>,
}

impl Bands {
    fn new(points: &[V], indices: &[u32]) -> Self {
        let (lo, hi) = points
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| {
                (lo.min(p[0]), hi.max(p[0]))
            });
        let mut bands = Self {
            start: lo,
            width: ((hi - lo) / BANDS as f64).max(1e-20),
            ids: std::array::from_fn(|_| Vec::new()),
            broad: Vec::new(),
        };
        for (index, tri) in indices.as_chunks::<3>().0.iter().enumerate() {
            let [a, b, c] = tri.map(|i| points[i as usize][0]);
            let first = bands.at(a.min(b).min(c));
            let last = bands.at(a.max(b).max(c));
            if last - first > 8 {
                bands.broad.push(index as u32);
            } else {
                for band in &mut bands.ids[first..=last] {
                    band.push(index as u32);
                }
            }
        }
        bands
    }

    fn at(&self, x: f64) -> usize {
        (((x - self.start) / self.width) as usize).min(BANDS - 1)
    }

    fn front(&self, point: [f64; 2], points: &[V], indices: &[u32]) -> Option<f64> {
        self.ids[self.at(point[0])]
            .iter()
            .chain(&self.broad)
            .filter_map(|&i| {
                let j = i as usize * 3;
                let tri = [indices[j], indices[j + 1], indices[j + 2]].map(|k| points[k as usize]);
                intersection(point, tri)
            })
            .max_by(f64::total_cmp)
    }
}

fn intersection([x, y]: [f64; 2], [a, b, c]: [V; 3]) -> Option<f64> {
    let [dx, dy] = [x - a[0], y - a[1]];
    let [bx, by] = [b[0] - a[0], b[1] - a[1]];
    let [cx, cy] = [c[0] - a[0], c[1] - a[1]];
    let det = bx * cy - by * cx;
    if det == 0. {
        return None;
    }
    let u = (dx * cy - dy * cx) / det;
    let v = (bx * dy - by * dx) / det;
    (u >= -1e-10 && v >= -1e-10 && u + v <= 1. + 1e-10)
        .then(|| a[2] + u * (b[2] - a[2]) + v * (c[2] - a[2]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projects_to_the_camera_facing_surface_and_keeps_misses_in_order() {
        let part = serde_json::from_value(serde_json::json!({
            "name":"shell","shape":{"type":"box","center":[4,3,2],"size":[2,2,2]}
        }))
        .unwrap();
        let mesh = super::super::generate(&part).unwrap();
        let mut plan = Projection {
            part: "shell".into(),
            origin: [4., 3., 2.],
            right: [1., 0., 0.],
            up: [0., 1., 0.],
            offset: 0.01,
            points: vec![[0., 0.], [3., 3.], [0.5, -0.5]],
        };
        assert_eq!(
            plan.cast(&mesh).unwrap(),
            [Some([4., 3., 3.01]), None, Some([4.5, 2.5, 3.01])]
        );
        plan.right = [-1., 0., 0.];
        assert_eq!(plan.cast(&mesh).unwrap()[0], Some([4., 3., 0.99]));
    }
}
