use super::{model, Anchor, Axis, BTreeMap, Constraint, Mesh, Part, Relation, Shape, Transform};

#[derive(Clone, Copy)]
pub(super) struct Bounds {
    min: [f64; 3],
    max: [f64; 3],
}

impl Bounds {
    // Boxes have exact authored bounds. Using their rounded render vertices
    // as the scale denominator can introduce large errors far from the origin.
    pub(super) fn design(self, part: &Part) -> Self {
        if let Shape::Box { center, size } = part.shape {
            Self {
                min: std::array::from_fn(|i| center[i] - size[i] * 0.5),
                max: std::array::from_fn(|i| center[i] + size[i] * 0.5),
            }
        } else {
            self
        }
    }

    pub(super) fn measure(mesh: &Mesh) -> Self {
        let mut min = [f64::INFINITY; 3];
        let mut max = [f64::NEG_INFINITY; 3];
        // Only vertices belonging to a triangle define the visible surface.
        for &i in &mesh.indices {
            for (axis, x) in mesh.positions[i as usize]
                .map(f64::from)
                .into_iter()
                .enumerate()
            {
                min[axis] = min[axis].min(x);
                max[axis] = max[axis].max(x);
            }
        }
        Self { min, max }
    }

    pub(super) fn size(&self, axis: Axis) -> f64 {
        self.max[axis as usize] - self.min[axis as usize]
    }

    pub(super) fn point(&self, axis: Axis, anchor: Anchor) -> f64 {
        let i = axis as usize;
        match anchor {
            Anchor::Min => self.min[i],
            Anchor::Max => self.max[i],
            Anchor::Center => (self.min[i] + self.max[i]) / 2.,
        }
    }
}

pub(super) fn adjust(
    part: &mut Part,
    rules: &[Constraint<'_>],
    bounds: &BTreeMap<String, Bounds>,
) -> Result<Bounds, String> {
    let mut measured = bounds[&part.name];
    let mut scale = [1.; 3];
    for c in rules {
        if let Relation::MatchSize {
            uniform, factor, ..
        } = c.relation
        {
            let ratio = c.goal(bounds[c.reference]) / measured.size(c.axis);
            if factor <= 0. || ratio <= 0. || !ratio.is_finite() {
                return Err("match_size needs a positive factor, target extent and result".into());
            }
            if uniform {
                scale.fill(ratio);
            } else {
                scale[c.axis as usize] = ratio;
            }
        }
    }
    if scale != [1.; 3] {
        let pivot = [Axis::X, Axis::Y, Axis::Z].map(|a| measured.point(a, Anchor::Center));
        resize(&mut part.shape, scale, pivot)?;
        measured = Bounds::measure(&model::generate(part)?);
    }

    let mut offset = [0.; 3];
    let resized = measured.design(part);
    for c in rules {
        if let Relation::Align { anchor, .. } = c.relation {
            offset[c.axis as usize] = c.goal(bounds[c.reference]) - resized.point(c.axis, anchor);
        }
    }
    if offset != [0.; 3] {
        Transform {
            scale: 1.,
            pivot: [0.; 3],
            offset,
        }
        .apply(&mut part.shape);
        measured = Bounds::measure(&model::generate(part)?);
    }

    // Recheck against generated float32 geometry, including any loss of
    // precision when translating a small object far from its original location.
    for c in rules {
        let expected = c.goal(bounds[c.reference]);
        let actual = match c.relation {
            Relation::Align { anchor, .. } => measured.point(c.axis, anchor),
            Relation::MatchSize { .. } => measured.size(c.axis),
        };
        let i = c.axis as usize;
        let magnitude = measured.max[i].abs().max(measured.min[i].abs());
        if (expected - actual).abs() > 4. * f64::from(f32::EPSILON) * magnitude {
            return Err(format!(
                "constraint requires {expected} m but generated {actual} m"
            ));
        }
    }
    Ok(measured.design(part))
}

// Stretch shapes that can represent independent axis scales without changing
// their native type. Uniform resizing works for every editable shape.
fn resize(shape: &mut Shape, scale: [f64; 3], pivot: [f64; 3]) -> Result<(), String> {
    if scale == [scale[0]; 3] {
        Transform {
            scale: scale[0],
            pivot,
            offset: [0.; 3],
        }
        .apply(shape);
        return Ok(());
    }
    let position = |p: &mut [f64; 3]| {
        for i in 0..3 {
            if scale[i] != 1. {
                p[i] = pivot[i] + (p[i] - pivot[i]) * scale[i];
            }
        }
    };
    match shape {
        Shape::Box { center, size }
        | Shape::Ellipsoid {
            center,
            radii: size,
            ..
        } => {
            position(center);
            for i in 0..3 {
                size[i] *= scale[i];
            }
        }
        Shape::Mesh(mesh) => {
            mesh.positions.iter_mut().for_each(position);
            for normal in mesh.normals.iter_mut().flatten() {
                for i in 0..3 {
                    normal[i] /= scale[i];
                }
            }
        }
        Shape::MeshBuffer(mesh) => {
            let mut center = std::array::from_fn(|i| mesh.origin[i] + mesh.offset[i]);
            position(&mut center);
            for i in 0..3 {
                mesh.offset[i] = center[i] - mesh.origin[i];
                mesh.scale[i] *= scale[i];
            }
        }
        Shape::SectionLoft(loft) => loft.sections.iter_mut().flatten().for_each(position),
        Shape::SplineSurface(surface) => surface.grid.iter_mut().flatten().for_each(position),
        _ => {
            return Err(
                "this shape requires uniform scaling, set uniform to true in match_size".into(),
            )
        }
    }
    Ok(())
}
