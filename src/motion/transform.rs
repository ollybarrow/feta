//! The same rest-space TRS composition is used by the GLB writer and the tests.
use crate::animation::{rotate, Key};
pub(super) use crate::model::math::{add, cross, dot, scale, sub, unit, V};

pub type Q = [f64; 4];
pub const ID: Q = [0., 0., 0., 1.];
pub const Y: V = [0., 1., 0.];
const AXES: [V; 3] = [[1., 0., 0.], Y, [0., 0., 1.]];

pub fn len(p: V) -> f64 {
    dot(p, p).sqrt()
}
fn xyz([x, y, z, _]: Q) -> V {
    [x, y, z]
}
pub fn spin(axis: V, degrees: f64) -> Q {
    let (s, c) = (degrees.to_radians() * 0.5).sin_cos();
    let [x, y, z] = scale(axis, s);
    [x, y, z, c]
}
pub fn product(a: Q, b: Q) -> Q {
    let (u, v) = (xyz(a), xyz(b));
    let [x, y, z] = add(cross(u, v), add(scale(v, a[3]), scale(u, b[3])));
    [x, y, z, a[3] * b[3] - dot(u, v)]
}
pub fn align(a: V, b: V) -> Q {
    let c = cross(a, b);
    let d = dot(a, b);
    if let Some(n) = unit(c) {
        return spin(n, len(c).atan2(d).to_degrees());
    }
    if d > 0. {
        return ID;
    }
    let side = if a[0].abs() < 0.9 { AXES[0] } else { Y };
    spin(unit(cross(a, side)).unwrap(), 180.)
}

#[derive(Clone, Copy)]
pub struct Frame {
    axes: [V; 3],
    origin: V,
}
impl Frame {
    pub const REST: Self = Self {
        axes: AXES,
        origin: [0.; 3],
    };
    pub(super) fn vector(self, p: V) -> V {
        let [a, b, c] = self.axes;
        add(add(scale(a, p[0]), scale(b, p[1])), scale(c, p[2]))
    }
    pub fn point(self, p: V) -> V {
        add(self.origin, self.vector(p))
    }
    // A link cannot parent another joint. All parents are rigid.
    pub fn local(self, p: V) -> V {
        self.axes.map(|v| dot(sub(p, self.origin), v))
    }
    pub fn child(self, pivot: V, basis: Q, k: Key) -> Self {
        let [x, y, z, w] = basis;
        let axes = AXES.map(|axis| {
            let v = rotate([-x, -y, -z, w], axis);
            let scaled = std::array::from_fn(|i| v[i] * k.scale[i]);
            self.vector(rotate(k.rotation, scaled))
        });
        let mut next = Self {
            axes,
            origin: [0.; 3],
        };
        next.origin = sub(self.point(add(pivot, k.offset)), next.vector(pivot));
        next
    }
    pub fn difference(self, b: Self) -> f64 {
        let mut delta = len(sub(self.origin, b.origin));
        for i in 0..3 {
            delta = delta.max(len(sub(self.axes[i], b.axes[i])));
        }
        delta
    }
}
