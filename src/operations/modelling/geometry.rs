use super::*;
use crate::model::{
    math::{cross, dot, unit},
    Shape,
};
use std::array::from_fn;

pub(super) fn direction(a: &Value) -> Result<V> {
    unit(arg(a, "direction")?).ok_or_else(|| "direction must be a nonzero vector".into())
}

const BASIS: [V; 3] = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];

#[derive(Clone, Copy)]
pub(super) struct Linear {
    pivot: V,
    columns: [V; 3],
    normal_columns: [V; 3],
    reverse: bool,
    uniform: Option<f64>,
}

impl Linear {
    pub(super) fn from_rotation(rows: [V; 3]) -> Self {
        let columns = from_fn(|i| rows.map(|row| row[i]));
        Self {
            pivot: [0.; 3],
            columns,
            normal_columns: columns,
            reverse: false,
            uniform: Some(1.),
        }
    }

    pub(super) fn rotation(pivot: V, axis: V, degrees: f64) -> Self {
        let (s, c) = (degrees % 360.).to_radians().sin_cos();
        let columns = BASIS.map(|v| {
            add(
                add(scale(v, c), scale(cross(axis, v), s)),
                scale(axis, dot(axis, v) * (1. - c)),
            )
            .map(|x| {
                if (x - x.round()).abs() < 1e-14 {
                    x.round()
                } else {
                    x
                }
            })
        });
        Self {
            pivot,
            columns,
            normal_columns: columns,
            reverse: false,
            uniform: Some(1.),
        }
    }

    fn stretch(pivot: V, factors: V) -> Self {
        let [x, y, z] = factors.map(f64::abs);
        Self {
            pivot,
            uniform: (x == y && x == z).then_some(x),
            columns: from_fn(|i| scale(BASIS[i], factors[i])),
            // Inverse transpose, including mirrors.
            normal_columns: from_fn(|i| scale(BASIS[i], factors[i].recip())),
            reverse: factors.iter().any(|x| *x < 0.),
        }
    }

    pub(super) fn apply(
        self,
        part: &mut Part,
        source: &Mesh,
        baked: &mut Vec<String>,
    ) -> Result<()> {
        if self.columns == BASIS {
            return Ok(());
        }
        let vector =
            |[a, b, c]: [V; 3], [x, y, z]: V| add(add(scale(a, x), scale(b, y)), scale(c, z));
        let point = |p| add(self.pivot, vector(self.columns, sub(p, self.pivot)));
        let spline = |spec: &mut crate::model::SplineSurface, k: f64| {
            spec.grid.iter_mut().flatten().for_each(|p| *p = point(*p));
            spec.flip ^= self.reverse;
            spec.tolerance *= k;
        };
        match &mut part.shape {
            Shape::Box { center, size }
                if self
                    .columns
                    .iter()
                    .all(|v| v.iter().filter(|&&x| x != 0.).count() == 1) =>
            {
                *center = point(*center);
                *size = vector(self.columns, *size).map(f64::abs);
            }
            Shape::Ellipsoid { center, radii, .. }
                if !self.reverse
                    && (0..3).all(|i| {
                        self.columns[i][i] > 0.
                            && self.columns[i] == scale(BASIS[i], self.columns[i][i])
                    }) =>
            {
                *center = point(*center);
                *radii = vector(self.columns, *radii);
            }
            Shape::SectionLoft(spec) if !self.reverse => {
                for p in spec.sections.iter_mut().flatten() {
                    *p = point(*p);
                }
            }
            Shape::SplineSurface(spec) => spline(spec, 1.),
            Shape::SplinePanel { surface, thickness } if self.uniform.is_some() => {
                let k = self.uniform.unwrap();
                spline(surface, k);
                *thickness *= k;
            }
            _ => {
                mesh::bake(part, source, baked)?;
                let Shape::Mesh(mesh) = &mut part.shape else {
                    unreachable!()
                };
                for p in &mut mesh.positions {
                    *p = point(*p);
                }
                for n in mesh.normals.iter_mut().flatten() {
                    *n = unit(vector(self.normal_columns, *n))
                        .ok_or("invalid transformed normal")?;
                }
                if self.reverse {
                    for triangle in mesh.indices.chunks_exact_mut(3) {
                        triangle.swap(1, 2);
                    }
                }
            }
        }
        Ok(())
    }
}

pub(super) fn transform(edit: &mut Edit, op: &str, a: &Value) -> Result<()> {
    let middle = center(edit.group);
    let pivot = optional(a, "pivot", middle)?;
    let apply = match op {
        "scene_translate" => {
            edit.shift(arg(a, "offset")?);
            return Ok(());
        }
        "scene_scale" | "scene_fit_box" => {
            let (factor, offset) = if op == "scene_scale" {
                (positive(arg(a, "factor")?)?, [0.; 3])
            } else {
                let target: V = lengths(arg(a, "size")?)?;
                let size = span(edit.group);
                let factor = (0..3)
                    .filter(|&i| size[i] > 0.)
                    .map(|i| target[i] / size[i])
                    .fold(f64::INFINITY, f64::min);
                (factor, sub(optional(a, "center", [0.; 3])?, middle))
            };
            let change = Transform {
                scale: factor,
                pivot,
                offset,
            };
            for &i in &edit.selected {
                change.apply(&mut edit.scene.parts[i].shape);
            }
            return Ok(());
        }
        "scene_resize" => {
            let target: V = lengths(arg(a, "size")?)?;
            let size = lengths(span(edit.group)).map_err(|_| "cannot resize a zero span")?;
            Linear::stretch(middle, from_fn(|i| target[i] / size[i]))
        }
        "scene_rotate" => Linear::rotation(pivot, direction(a)?, arg(a, "degrees")?),
        "scene_mirror" => {
            let k = axis(a)?;
            let mut factors = [1.; 3];
            factors[k] = -1.;
            let plane = scale(BASIS[k], arg(a, "plane")?);
            let mirror = Linear::stretch(plane, factors);
            if a.get("copyPrefix").is_some() {
                return arrays::copies(
                    edit,
                    &[arrays::Placement::Linear(mirror)],
                    Some(name(a, "copyPrefix")?),
                );
            }
            mirror
        }
        _ => unreachable!(),
    };
    for &i in &edit.selected {
        apply.apply(&mut edit.scene.parts[i], edit.meshes[i], &mut edit.baked)?;
    }
    Ok(())
}
