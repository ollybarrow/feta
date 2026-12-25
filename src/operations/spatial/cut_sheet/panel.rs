//! Only named, prismatic stock. Keep the authored dimensions in double
//! precision and match each edge to the walls of both generated meshes.
use super::{Fault, Mesh, Point};
use crate::model::{Plane, Shape};
use std::collections::HashSet;

pub(super) struct Panel {
    pub plane: Plane,
    pub rings: Vec<Vec<Point>>,
    pub min: Point,
    pub size: Point,
    depth: Point,
    pub chord_mm: f64,
    is_box: bool,
}

type Key = [u32; 2];

fn edge(a: Key, b: Key, cap: usize) -> (Key, Key, usize) {
    (a.min(b), a.max(b), cap)
}

impl Panel {
    pub fn read(shape: &Shape) -> Result<Self, Fault> {
        let mut chord_mm = 0.;
        let (plane, rings, depth) = match shape {
            Shape::ProfileExtrusion(spec) => {
                let k = spec.plane.axes()[2];
                let base = spec.origin[k];
                let (rings, sagitta) = spec.cut_rings()?;
                chord_mm = sagitta * 1000.;
                if chord_mm > 0.05 {
                    return Err(
                        "cut chord error exceeds 0.05 mm, reduce profile tolerance and rebuild"
                            .into(),
                    );
                }
                (spec.plane, rings, [base, base + spec.distance])
            }
            Shape::Box { center, size } => {
                let plane = [Plane::Xy, Plane::Xz, Plane::Yz]
                    .into_iter()
                    .find(|plane| {
                        let [u, v, k] = plane.axes();
                        size[k] < size[u].min(size[v])
                    })
                    .ok_or("a box panel must have a unique shortest dimension")?;
                let [u, v, k] = plane.axes();
                let span = |i: usize| [center[i] - size[i] * 0.5, center[i] + size[i] * 0.5];
                let [a, b] = span(u);
                let [c, d] = span(v);
                (plane, vec![vec![[a, c], [b, c], [b, d], [a, d]]], span(k))
            }
            _ => return Err("select only box panels and through-cut profile extrusions".into()),
        };
        let mut min = rings[0][0];
        let mut max = min;
        for p in &rings[0] {
            for k in 0..2 {
                min[k] = min[k].min(p[k]);
                max[k] = max[k].max(p[k]);
            }
        }
        let size = std::array::from_fn(|k| (max[k] - min[k]) * 1000.);
        let mut depth = depth;
        depth.sort_by(f64::total_cmp);
        Ok(Self {
            plane,
            rings,
            min,
            size,
            depth,
            chord_mm,
            is_box: matches!(shape, Shape::Box { .. }),
        })
    }

    pub fn thickness(&self) -> f64 {
        (self.depth[1] - self.depth[0]) * 1000.
    }

    pub fn area(&self) -> f64 {
        // Local coordinates avoid cancellation on translated panels. The
        // profile sampler winds openings in the opposite direction.
        self.rings
            .iter()
            .map(|r| {
                let [x, y] = self.min;
                r.iter()
                    .zip(r.iter().cycle().skip(1))
                    .map(|(a, b)| (a[0] - x) * (b[1] - y) - (a[1] - y) * (b[0] - x))
                    .sum::<f64>()
                    * 500_000.
            })
            .sum()
    }

    pub fn check(&self, mesh: &Mesh) -> Result<f64, Fault> {
        let [u, v, k] = self.plane.axes();
        let bounds = super::super::bounds(mesh);
        let cap = [bounds.low[k], bounds.high[k]];
        let mut actual = HashSet::new();
        let key = |p: [f32; 3]| [p[u].to_bits(), p[v].to_bits()];
        for tri in mesh.indices.chunks_exact(3) {
            let [a, b, c] = [tri[0], tri[1], tri[2]].map(|i| mesh.positions[i as usize]);
            if a[k] == b[k] && b[k] == c[k] {
                continue;
            }
            // A side triangle has exactly one edge on one of the two caps.
            for (p, q) in [(a, b), (b, c), (c, a)] {
                if p[k] == q[k] {
                    let i = cap
                        .iter()
                        .position(|&z| z == f64::from(p[k]))
                        .ok_or("unexpected depth on panel wall")?;
                    actual.insert(edge(key(p), key(q), i));
                }
            }
        }
        // Packed box corners can move to the quantized bounds. Profile
        // extrusions always preserve their float32 position attributes.
        let corner = |p: Point| -> [f64; 2] {
            std::array::from_fn(|j| {
                let axis = [u, v][j];
                if !self.is_box {
                    f64::from(p[j] as f32)
                } else if p[j] == self.min[j] {
                    bounds.low[axis]
                } else {
                    bounds.high[axis]
                }
            })
        };
        let mut peak: f64 = 0.;
        for ring in &self.rings {
            for (&a, &b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                let [x, y] = corner(a);
                let [p, q] = [a, b].map(|t| corner(t).map(|c| (c as f32).to_bits()));
                for (i, z) in cap.iter().enumerate() {
                    if !actual.remove(&edge(p, q, i)) {
                        return Err(format!("missing cut edge on {:?}", mesh.name).into());
                    }
                    peak = peak.max((x - a[0]).hypot(y - a[1]).hypot(z - self.depth[i]) * 1000.);
                }
            }
        }
        if !actual.is_empty() || peak > 0.05 {
            return Err(format!(
                "panel {:?} differs from cut outline or exceeds 0.05 mm",
                mesh.name
            )
            .into());
        }
        Ok(peak)
    }
}
