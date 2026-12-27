use crate::model::Shape;

type Point = [f64; 3];

/// A uniform positive scale preserves every native shape and its normals.
/// Positions change in world space, length fields in local space.
pub(crate) struct Transform {
    pub scale: f64,
    pub pivot: Point,
    pub offset: Point,
}

impl Transform {
    fn position(&self, point: &mut Point) {
        for (i, value) in point.iter_mut().enumerate() {
            if self.scale != 1. {
                *value = (*value - self.pivot[i]) * self.scale + self.pivot[i];
            }
            *value += self.offset[i];
        }
    }

    fn lengths(&self, values: &mut [f64]) {
        for value in values {
            *value *= self.scale;
        }
    }

    pub(crate) fn apply(&self, shape: &mut Shape) {
        if let Shape::SplinePanel { thickness, .. } = shape {
            *thickness *= self.scale;
        }
        match shape {
            Shape::MeshBuffer(buf) => {
                let mut center = std::array::from_fn(|i| buf.origin[i] + buf.offset[i]);
                self.position(&mut center);
                buf.offset = std::array::from_fn(|i| center[i] - buf.origin[i]);
                self.lengths(&mut buf.scale);
            }
            Shape::Mesh(mesh) => {
                for p in &mut mesh.positions {
                    self.position(p);
                }
            }
            Shape::SectionLoft(loft) => {
                for p in loft.sections.iter_mut().flatten() {
                    self.position(p);
                }
            }
            Shape::ProfileExtrusion(spec) => {
                self.position(&mut spec.origin);
                spec.scale_local(self.scale);
            }
            Shape::SplineSurface(surface) | Shape::SplinePanel { surface, .. } => {
                for p in surface.grid.iter_mut().flatten() {
                    self.position(p);
                }
                surface.tolerance *= self.scale;
            }
            Shape::Lathe(lathe) => {
                self.position(&mut lathe.origin);
                for station in &mut lathe.profile {
                    self.lengths(station);
                }
            }
            Shape::RadialPattern(pattern) => {
                self.position(&mut pattern.origin);
                self.apply(&mut pattern.shape);
            }
            Shape::Box { center, size }
            | Shape::Ellipsoid {
                center,
                radii: size,
                ..
            } => {
                self.position(center);
                self.lengths(size);
            }
            Shape::Loft { rings, .. } => {
                for ring in rings {
                    self.position(&mut ring.center);
                    self.lengths(&mut ring.radius);
                }
            }
        }
    }
}
