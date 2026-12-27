//! Open tensor-product surfaces interpolating an ordered rectangular XYZ grid.
mod fit;
mod layout;
pub(super) mod panel;
mod patch;
mod solid;
#[cfg(test)]
mod tests;

use super::math::{cross, dot, scale, sub, valid_coord, valid_length, V};
use super::Mesh;
use layout::{samples, Layout};
use patch::{normal, patches, point};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SplineSurface {
    pub grid: Vec<Vec<V>>,
    pub tolerance: f64,
    #[serde(
        default,
        deserialize_with = "super::wire::supplied",
        skip_serializing_if = "Option::is_none"
    )]
    pub u: Option<Vec<f64>>,
    #[serde(
        default,
        deserialize_with = "super::wire::supplied",
        skip_serializing_if = "Option::is_none"
    )]
    pub v: Option<Vec<f64>>,
    #[serde(default)]
    pub flip: bool,
}

struct Axes {
    u: Vec<f64>,
    v: Vec<f64>,
}

fn locate(axis: &[f64], x: f64) -> (usize, f64) {
    let i = axis.partition_point(|&t| t <= x).clamp(1, axis.len() - 1) - 1;
    (i, (x - axis[i]) / (axis[i + 1] - axis[i]))
}

fn knots(values: Option<&[f64]>, n: usize) -> Result<Vec<f64>, String> {
    let Some(k) = values else {
        return Ok((0..n).map(|i| i as f64 / (n - 1) as f64).collect());
    };
    if k.len() != n {
        return Err("spline_surface needs one u knot per column and one v knot per row".into());
    }
    let span = k[n - 1] - k[0];
    let normalized: Vec<_> = k.iter().map(|x| (x - k[0]) / span).collect();
    if !span.is_finite()
        || span <= 0.
        || normalized.iter().any(|x| !x.is_finite())
        || normalized.windows(2).any(|w| w[1] - w[0] < 1e-7)
    {
        return Err("spline_surface knots must increase by at least 1e-7 of their span".into());
    }
    Ok(normalized)
}

impl SplineSurface {
    fn axes(&self) -> Result<Axes, String> {
        let rows = self.grid.len();
        let cols = self.grid.first().map_or(0, Vec::len);
        if !(2..=64).contains(&rows)
            || !(2..=64).contains(&cols)
            || self.grid.iter().any(|row| row.len() != cols)
            || !self
                .grid
                .iter()
                .flatten()
                .flatten()
                .copied()
                .all(valid_coord)
        {
            return Err("spline_surface needs a rectangular grid of 2..64 rows and columns of valid XYZ coordinates".into());
        }
        if !valid_length(self.tolerance) {
            return Err("spline_surface requires a positive tolerance up to 1e9 metres".into());
        }
        Ok(Axes {
            u: knots(self.u.as_deref(), cols)?,
            v: knots(self.v.as_deref(), rows)?,
        })
    }

    pub(crate) fn bound(&self) -> Result<f64, String> {
        Ok(Layout::new(&patches(self, &self.axes()?), self.tolerance)?.bound)
    }
}

pub(super) fn build(mesh: &mut Mesh, spec: &SplineSurface) -> Result<(), String> {
    tessellate(mesh, spec).map(|_| ())
}

fn tessellate(mesh: &mut Mesh, spec: &SplineSurface) -> Result<usize, String> {
    let axes = spec.axes()?;
    let net = patches(spec, &axes);
    let layout = Layout::new(&net, spec.tolerance)?;
    let us = samples(&layout.u, &axes.u);
    let vs = samples(&layout.v, &axes.v);
    mesh.reserve(us.len() * vs.len(), 6 * (us.len() - 1) * (vs.len() - 1));
    mesh.surface.keep_positions = true;
    for &(j, v, t) in &vs {
        for &(i, u, s) in &us {
            let p = &net[j][i];
            let n = normal(p, u, v).ok_or("spline_surface has a singular tangent frame")?;
            mesh.vertex(point(p, u, v), if spec.flip { scale(n, -1.) } else { n });
            mesh.texcoords.push([s, t]);
        }
    }
    let width = us.len();
    for j in 0..vs.len() - 1 {
        for i in 0..width - 1 {
            let a = j * width + i;
            let (b, c, d) = (a + 1, a + width, a + width + 1);
            for mut tri in [[a, b, d], [a, d, c]] {
                if spec.flip {
                    tri.swap(1, 2);
                }
                let [x, y, z] = tri.map(|i| mesh.positions[i].map(f64::from));
                let face = cross(sub(y, x), sub(z, x));
                if tri
                    .iter()
                    .any(|&i| dot(face, mesh.normals[i].map(f64::from)) <= 0.)
                {
                    return Err(format!("spline_surface folded or collapsed near cell ({i}, {j}); check sample ordering and scale or refine tolerance"));
                }
                mesh.indices.extend(tri.map(|i| i as u32));
            }
        }
    }
    Ok(width)
}
