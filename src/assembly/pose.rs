//! A solved pose maps original world coordinates to assembled coordinates.
//! Keep positions in mm until editing a native (metre) shape.
use crate::{
    model::{
        math::{add, scale, V},
        Indexed, Mesh, Part, Shape,
    },
    semantic::Transform,
};

#[derive(Clone, Copy)]
pub(super) struct Pose {
    pub axes: [V; 3], // Images of the three positive unit vectors (columns)
    pub offset: V,
}

impl Pose {
    pub const IDENTITY: Self = Self {
        axes: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
        offset: [0.; 3],
    };

    pub fn vector(self, v: V) -> V {
        add(
            add(scale(self.axes[0], v[0]), scale(self.axes[1], v[1])),
            scale(self.axes[2], v[2]),
        )
    }

    pub fn point(self, p: V) -> V {
        add(self.vector(p), self.offset)
    }

    pub fn rotated(self, degrees: V) -> Self {
        // Apply local X, then Y, then Z and finally the reference frame.
        let mut axes = Self::IDENTITY.axes;
        for (i, angle) in degrees.into_iter().enumerate() {
            let (s, c) = (angle % 360.).to_radians().sin_cos();
            let (a, b) = ((i + 1) % 3, (i + 2) % 3);
            for v in &mut axes {
                (v[a], v[b]) = (v[a] * c - v[b] * s, v[a] * s + v[b] * c);
            }
        }
        axes = axes.map(|v| {
            self.vector(v).map(|x| {
                if (x - x.round()).abs() < 1e-14 {
                    x.round()
                } else {
                    x
                }
            })
        });
        Self {
            axes,
            offset: [0.; 3],
        }
    }

    pub fn translate(part: &mut Part, mm: V) {
        Transform {
            scale: 1.,
            pivot: [0.; 3],
            offset: scale(mm, 0.001),
        }
        .apply(&mut part.shape);
    }

    /// Returns true if preserving the original tessellation required baking
    /// a shape into an indexed mesh. Pure translations always stay native.
    pub fn apply(self, part: &mut Part, original: &Mesh) -> bool {
        if self.axes == Self::IDENTITY.axes {
            Self::translate(part, self.offset);
            return false;
        }
        let position = |p: V| add(self.vector(p), scale(self.offset, 0.001));
        match &mut part.shape {
            Shape::Box { center, size } if self.axes.iter().flatten().all(|x| x.fract() == 0.) => {
                *center = position(*center);
                *size = self.vector(*size).map(f64::abs);
            }
            Shape::Lathe(spec) => {
                spec.origin = position(spec.origin);
                spec.axis = self.vector(spec.axis);
            }
            Shape::SectionLoft(spec) => {
                for p in spec.sections.iter_mut().flatten() {
                    *p = position(*p);
                }
            }
            Shape::SplineSurface(spec) | Shape::SplinePanel { surface: spec, .. } => {
                for p in spec.grid.iter_mut().flatten() {
                    *p = position(*p);
                }
            }
            Shape::Mesh(spec) => {
                for p in &mut spec.positions {
                    *p = position(*p);
                }
                for n in spec.normals.iter_mut().flatten() {
                    *n = self.vector(*n);
                }
            }
            _ => {
                part.shape = Shape::Mesh(Indexed {
                    positions: original
                        .positions
                        .iter()
                        .map(|p| position(p.map(f64::from)))
                        .collect(),
                    normals: Some(
                        original
                            .normals
                            .iter()
                            .map(|n| self.vector(n.map(f64::from)))
                            .collect(),
                    ),
                    indices: original.indices.clone(),
                    texcoords: (!original.texcoords.is_empty()).then(|| original.texcoords.clone()),
                    colors: (!original.colors.is_empty()).then(|| original.colors.clone()),
                });
                return true;
            }
        }
        false
    }
}
