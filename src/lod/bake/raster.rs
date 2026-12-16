//! Map texel centers back to the triangle and barycentric coordinates of
//! each chart. Reject chart overlap even if it falls between texel centers.
use crate::model::Mesh;

type Uv = [f64; 2];
type Triangle = [Uv; 3];

#[derive(Clone, Copy)]
pub(super) struct Hit {
    pub vertices: [usize; 3],
    pub weights: [f32; 3],
}

impl Hit {
    pub(super) fn sample<const N: usize>(&self, values: &[[f32; N]]) -> [f32; 3] {
        std::array::from_fn(|k| {
            (0..3)
                .map(|j| values[self.vertices[j]][k] * self.weights[j])
                .sum()
        })
    }
}

fn edge(a: Uv, b: Uv, p: Uv) -> f64 {
    (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])
}

fn separated(a: Triangle, b: Triangle) -> bool {
    let sign = edge(a[0], a[1], a[2]).signum();
    (0..3).any(|i| {
        b.iter()
            .all(|&p| sign * edge(a[i], a[(i + 1) % 3], p) <= 1e-15)
    })
}

fn span(points: Triangle, axis: usize, n: usize) -> std::ops::RangeInclusive<usize> {
    let v = points.map(|p| ((p[axis] * n as f64) as usize).min(n - 1));
    *v.iter().min().unwrap()..=*v.iter().max().unwrap()
}

pub(super) fn raster(mesh: &Mesh, n: usize) -> Option<Vec<Option<Hit>>> {
    const BINS: usize = 64;
    if mesh.texcoords.len() != mesh.positions.len()
        || mesh.normals.len() != mesh.positions.len()
        || !mesh
            .texcoords
            .iter()
            .flatten()
            .all(|x| (0. ..=1.).contains(x))
        || !mesh.indices.len().is_multiple_of(3)
    {
        return None;
    }
    let mut out = vec![None; n * n];
    let mut bins: Vec<Vec<Triangle>> = vec![Vec::new(); BINS * BINS];
    let mut checks = 2_000_000usize;
    let mut area = 0.;
    for tri in mesh.indices.as_chunks::<3>().0 {
        let vertices = tri.map(|i| i as usize);
        if vertices.iter().any(|&i| i >= mesh.positions.len()) {
            return None;
        }
        let t = vertices.map(|i| mesh.texcoords[i].map(f64::from));
        let d = edge(t[0], t[1], t[2]);
        area += 0.5 * d.abs();
        if d.abs() < 1e-12 || area > 1.000001 {
            return None;
        }
        for y in span(t, 1, BINS) {
            for x in span(t, 0, BINS) {
                let bin = &mut bins[y * BINS + x];
                checks = checks.checked_sub(bin.len() + 1)?;
                if bin.iter().any(|&u| !separated(t, u) && !separated(u, t)) {
                    return None;
                }
                bin.push(t);
            }
        }
        let [a, b, c] = t;
        for y in span(t, 1, n) {
            for x in span(t, 0, n) {
                let q = [x, y].map(|i| (i as f64 + 0.5) / n as f64);
                let weights = [edge(b, c, q), edge(c, a, q), edge(a, b, q)].map(|v| (v / d) as f32);
                if weights.iter().all(|&v| v >= -1e-8) {
                    out[y * n + x] = Some(Hit { vertices, weights });
                }
            }
        }
    }
    Some(out)
}
