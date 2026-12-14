//! Directed relationships between the world-space bounds of named parts.
use crate::{
    model::{self, Mesh, Part, Shape},
    project::{self, Snapshot},
    semantic::Transform,
};
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Axis {
    X,
    Y,
    Z,
}

#[derive(Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Anchor {
    Min,
    #[default]
    Center,
    Max,
}

#[derive(Deserialize)]
struct Constraint<'a> {
    target: &'a str,
    reference: &'a str,
    axis: Axis,
    #[serde(default)]
    offset: f64,
    #[serde(flatten)]
    relation: Relation,
}

fn one() -> f64 {
    1.
}

#[derive(Clone, Copy, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
enum Relation {
    Align {
        #[serde(default)]
        anchor: Anchor,
        reference_anchor: Option<Anchor>,
    },
    MatchSize {
        reference_axis: Option<Axis>,
        #[serde(default = "one")]
        factor: f64,
        #[serde(default)]
        uniform: bool,
    },
}

impl Constraint<'_> {
    fn conflicts(&self, other: &Self) -> bool {
        match (self.relation, other.relation) {
            (Relation::Align { .. }, Relation::Align { .. }) => self.axis == other.axis,
            (Relation::MatchSize { uniform: a, .. }, Relation::MatchSize { uniform: b, .. }) => {
                a || b || self.axis == other.axis
            }
            _ => false,
        }
    }

    fn goal(&self, reference: Bounds) -> f64 {
        let value = match self.relation {
            Relation::Align {
                anchor,
                reference_anchor,
            } => reference.point(self.axis, reference_anchor.unwrap_or(anchor)),
            Relation::MatchSize {
                reference_axis,
                factor,
                ..
            } => reference.size(reference_axis.unwrap_or(self.axis)) * factor,
        };
        value + self.offset
    }
}

#[derive(Clone, Copy)]
struct Bounds {
    min: [f64; 3],
    max: [f64; 3],
}

impl Bounds {
    // Boxes have exact authored bounds. Using their rounded render vertices
    // as the scale denominator can introduce large errors far from the origin.
    fn design(self, part: &Part) -> Self {
        if let Shape::Box { center, size } = part.shape {
            Self {
                min: std::array::from_fn(|i| center[i] - size[i] * 0.5),
                max: std::array::from_fn(|i| center[i] + size[i] * 0.5),
            }
        } else {
            self
        }
    }

    fn measure(mesh: &Mesh) -> Self {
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

    fn size(&self, axis: Axis) -> f64 {
        self.max[axis as usize] - self.min[axis as usize]
    }

    fn point(&self, axis: Axis, anchor: Anchor) -> f64 {
        let i = axis as usize;
        match anchor {
            Anchor::Min => self.min[i],
            Anchor::Max => self.max[i],
            Anchor::Center => (self.min[i] + self.max[i]) / 2.,
        }
    }
}

pub(super) fn solve(
    model: &mut Snapshot,
    locked: &BTreeSet<String>,
    items: &[Value],
) -> Result<(), String> {
    // Validate edited geometry and the aggregate mesh budget before traversing it.
    let mut bounds: BTreeMap<_, _> = project::session(model)?
        .meshes()
        .into_iter()
        .zip(&model.scene.parts)
        .map(|(m, p)| (p.name.clone(), Bounds::measure(m).design(p)))
        .collect();
    let mut pending = BTreeMap::<_, Vec<Constraint>>::new();
    for (i, item) in items.iter().enumerate() {
        if item
            .as_object()
            .is_none_or(|fields| fields.values().any(Value::is_null))
        {
            return Err(format!(
                "constraint {} must be an object without null fields",
                i + 1
            ));
        }
        let c = Constraint::deserialize(item).map_err(|e| format!("constraint {}: {e}", i + 1))?;
        for name in [c.target, c.reference] {
            if !bounds.contains_key(name) {
                return Err(format!("constraint {}: unknown part {name:?}", i + 1));
            }
        }
        if locked.contains(c.target) {
            return Err(format!(
                "constraint {}: part {:?} is locked",
                i + 1,
                c.target
            ));
        }
        let rules = pending.entry(c.target).or_default();
        if rules.iter().any(|prior| c.conflicts(prior)) {
            return Err(format!(
                "constraint {} conflicts with another constraint on {:?}",
                i + 1,
                c.target
            ));
        }
        rules.push(c);
    }

    // A reference is ready only after all its own size and position rules.
    while !pending.is_empty() {
        let name = pending
            .iter()
            .find(|(_, rules)| rules.iter().all(|c| !pending.contains_key(c.reference)))
            .map(|(&name, _)| name)
            .ok_or_else(|| format!("constraint cycle among {:?}", pending.keys()))?;
        let rules = pending.remove(name).unwrap();
        let part = model
            .scene
            .parts
            .iter_mut()
            .find(|p| p.name == name)
            .unwrap();
        let measured =
            adjust(part, &rules, &bounds).map_err(|e| format!("constraints on {name:?}: {e}"))?;
        *bounds.get_mut(name).unwrap() = measured;
    }
    Ok(())
}

fn adjust(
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
        _ => {
            return Err(
                "this shape requires uniform scaling, set uniform to true in match_size".into(),
            )
        }
    }
    Ok(())
}
