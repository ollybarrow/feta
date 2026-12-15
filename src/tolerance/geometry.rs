//! Read analytical dimensions where possible. Keep tessellated extents and
//! virtual process shrinkage distinct from the actual compensated geometry.
use super::{Adjustment, Feature};
use crate::{
    model::{Lathe, Mesh, Part, Scene, Shape},
    semantic::Transform,
    session::Session,
};
use serde_json::{json, Value};
use std::collections::BTreeMap;

struct Bounds {
    min: [f64; 3],
    max: [f64; 3],
}

impl Bounds {
    fn of(mesh: &Mesh) -> Self {
        let mut min = [f64::INFINITY; 3];
        let mut max = [f64::NEG_INFINITY; 3];
        for &index in &mesh.indices {
            for (i, v) in mesh.positions[index as usize]
                .map(f64::from)
                .into_iter()
                .enumerate()
            {
                min[i] = min[i].min(v);
                max[i] = max[i].max(v);
            }
        }
        Self { min, max }
    }

    fn center(&self) -> [f64; 3] {
        std::array::from_fn(|i| (self.min[i] + self.max[i]) * 0.5)
    }

    fn measure(&self, shape: &Shape, feature: Feature) -> Result<f64, String> {
        let axis = match feature {
            Feature::X => 0,
            Feature::Y => 1,
            Feature::Z => 2,
            Feature::Shaft | Feature::Bore | Feature::FacetedBore => {
                let Shape::Lathe(spec) = shape else {
                    return Err("diameter features need a native lathe".into());
                };
                let (inner, outer) = limits(spec);
                if matches!(feature, Feature::Shaft) {
                    return Ok(2000. * outer);
                }
                if !spec.closed || inner <= 0. {
                    return Err("a bore requires a closed annular lathe profile".into());
                }
                // The largest coaxial circular shaft that can pass between the
                // flat sides of a regular polygon is limited by its apothem.
                let factor = if matches!(feature, Feature::FacetedBore) {
                    (std::f64::consts::PI / spec.segments as f64).cos()
                } else {
                    1.
                };
                return Ok(2000. * inner * factor);
            }
        };
        let metres = match shape {
            Shape::Box { size, .. } => size[axis],
            Shape::Ellipsoid { radii, .. } => 2. * radii[axis],
            Shape::Lathe(spec) if (0..3).all(|i| i == axis || spec.axis[i] == 0.) => {
                let (lo, hi) = spec
                    .profile
                    .iter()
                    .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| {
                        (lo.min(p[0]), hi.max(p[0]))
                    });
                hi - lo
            }
            _ => self.max[axis] - self.min[axis],
        };
        Ok(metres * 1000.)
    }
}

fn limits(spec: &Lathe) -> (f64, f64) {
    spec.profile
        .iter()
        .fold((f64::INFINITY, 0.), |(lo, hi), &[_, r]| {
            (lo.min(r), hi.max(r))
        })
}

fn allowances(spec: &mut Lathe, bore: f64, shaft: f64) -> Result<(), String> {
    let (inner, outer) = limits(spec);
    // A global radial edit is ambiguous on steps, tapers and blind holes.
    // Restrict the edit to a rectangular sleeve or a solid round pin.
    let p = &spec.profile;
    if p.len() != 4
        || inner == outer
        || (!spec.closed && (p[0][1] != 0. || p[3][1] != 0.))
        || (0..4).any(|i| {
            let [x, r] = p[i];
            let [y, s] = p[(i + 1) % 4];
            (x == y) == (r == s)
        })
    {
        return Err("diameter allowances need a simple circular pin or straight sleeve".into());
    }
    if bore != 0. && !spec.closed {
        return Err("cannot change a bore on a solid pin".into());
    }
    let new_inner = inner + bore / 2000.;
    let new_outer = outer + shaft / 2000.;
    if new_outer <= new_inner || (spec.closed && new_inner <= 0.) {
        return Err("allowance would close the bore or remove the wall".into());
    }
    for [_, radius] in &mut spec.profile {
        *radius = if *radius == inner {
            new_inner
        } else {
            new_outer
        };
    }
    Ok(())
}

fn adjust(part: &mut Part, bounds: &Bounds, edit: &Adjustment) -> Result<f64, String> {
    if !(0.0..100.0).contains(&edit.shrink_percent) {
        return Err("shrink_percent must be at least zero and below 100".into());
    }
    if edit.bore_allowance_mm != 0. || edit.shaft_allowance_mm != 0. {
        let Shape::Lathe(spec) = &mut part.shape else {
            return Err("diameter allowances require a native lathe".into());
        };
        allowances(spec, edit.bore_allowance_mm, edit.shaft_allowance_mm)?;
    }
    let retained = 1. - edit.shrink_percent / 100.;
    if retained != 1. {
        let pivot = match &part.shape {
            Shape::Box { center, .. } | Shape::Ellipsoid { center, .. } => *center,
            Shape::Lathe(spec) => spec.origin,
            _ => bounds.center(),
        };
        Transform {
            scale: 1. / retained,
            pivot,
            offset: [0.; 3],
        }
        .apply(&mut part.shape);
    }
    Ok(retained)
}

struct Reading {
    before: Bounds,
    after: Bounds,
    retained: f64,
}

pub(super) struct Model {
    pub scene: Scene,
    pub edits: Vec<Value>,
    source: Scene,
    parts: BTreeMap<String, (usize, Reading)>,
}

impl Model {
    pub fn prepare(base: &Session, edits: &[Adjustment]) -> Result<Self, String> {
        let mut by_name = BTreeMap::new();
        for edit in edits {
            if by_name.insert(&edit.part, edit).is_some() {
                return Err(format!("duplicate adjustment for {:?}", edit.part));
            }
        }
        let source = base.scene();
        let mut scene = source.clone();
        let mut changes = vec![];
        let mut parts = BTreeMap::new();
        for (i, (part, mesh)) in scene.parts.iter_mut().zip(base.meshes()).enumerate() {
            let before = Bounds::of(mesh);
            let retained = if let Some(edit) = by_name.remove(&part.name) {
                let retained = adjust(part, &before, edit)
                    .map_err(|e| format!("adjustment for {:?}: {e}", part.name))?;
                changes.push(json!({"part":part.name,"shrink_percent":edit.shrink_percent,"scale":1./retained,
                    "bore_allowance_mm":edit.bore_allowance_mm,"shaft_allowance_mm":edit.shaft_allowance_mm}));
                retained
            } else {
                1.
            };
            let after = Bounds {
                min: before.min,
                max: before.max,
            };
            parts.insert(
                part.name.clone(),
                (
                    i,
                    Reading {
                        before,
                        after,
                        retained,
                    },
                ),
            );
        }
        if let Some(name) = by_name.keys().next() {
            return Err(format!("unknown part for adjustment {name:?}"));
        }
        if !edits.is_empty() {
            // Check all native constraints and float32 mesh precision again.
            let mut result = Session::default();
            result.load(scene.clone())?;
            for mesh in result.meshes() {
                parts.get_mut(&mesh.name).unwrap().1.after = Bounds::of(mesh);
            }
        }
        Ok(Self {
            scene,
            source,
            parts,
            edits: changes,
        })
    }

    pub fn read(&self, name: &str, feature: Feature) -> Result<(f64, f64, f64), String> {
        let (i, reading) = self
            .parts
            .get(name)
            .ok_or_else(|| format!("unknown part {name:?}"))?;
        let source = reading
            .before
            .measure(&self.source.parts[*i].shape, feature)?;
        let output = reading
            .after
            .measure(&self.scene.parts[*i].shape, feature)?;
        Ok((source, output, output * reading.retained))
    }
}
