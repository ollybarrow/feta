use serde_json::Value;
use std::ops::{Add, Mul, Neg, Sub};

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct V(pub f32, pub f32, pub f32);
impl V {
    pub const ZERO: Self = Self(0., 0., 0.);
    pub const UP: Self = Self(0., 1., 0.);
    pub const FRONT: Self = Self(0., 0., 1.);
    pub fn array(self) -> [f32; 3] {
        [self.0, self.1, self.2]
    }
    pub fn from(a: [f32; 3]) -> Self {
        Self(a[0], a[1], a[2])
    }
    pub fn dot(self, b: Self) -> f32 {
        self.0 * b.0 + self.1 * b.1 + self.2 * b.2
    }
    pub fn cross(self, b: Self) -> Self {
        Self(
            self.1 * b.2 - self.2 * b.1,
            self.2 * b.0 - self.0 * b.2,
            self.0 * b.1 - self.1 * b.0,
        )
    }
    pub fn unit(self) -> Self {
        let l = self.dot(self).sqrt();
        if l > 1e-18 {
            self * (1. / l)
        } else {
            Self::ZERO
        }
    }
    pub fn min(self, b: Self) -> Self {
        Self(self.0.min(b.0), self.1.min(b.1), self.2.min(b.2))
    }
    pub fn max(self, b: Self) -> Self {
        Self(self.0.max(b.0), self.1.max(b.1), self.2.max(b.2))
    }
    pub fn finite(self) -> bool {
        self.array().iter().all(|x| x.is_finite())
    }
}
impl Add for V {
    type Output = Self;
    fn add(self, b: Self) -> Self {
        Self(self.0 + b.0, self.1 + b.1, self.2 + b.2)
    }
}
impl Sub for V {
    type Output = Self;
    fn sub(self, b: Self) -> Self {
        self + (-b)
    }
}
impl Neg for V {
    type Output = Self;
    fn neg(self) -> Self {
        self * (-1.)
    }
}
impl Mul for V {
    type Output = Self;
    fn mul(self, b: Self) -> Self {
        Self(self.0 * b.0, self.1 * b.1, self.2 * b.2)
    }
}
impl Mul<f32> for V {
    type Output = Self;
    fn mul(self, b: f32) -> Self {
        Self(self.0 * b, self.1 * b, self.2 * b)
    }
}

pub(super) fn numbers<const N: usize>(v: &Value) -> Result<[f32; N], String> {
    let a = v
        .as_array()
        .filter(|a| a.len() == N)
        .ok_or_else(|| format!("expected {N} numbers"))?;
    let mut out = [0.; N];
    for (i, n) in a.iter().enumerate() {
        out[i] = n.as_f64().ok_or("expected finite number")? as f32;
        if !out[i].is_finite() {
            return Err("nonfinite coordinate".into());
        }
    }
    Ok(out)
}
pub(super) fn vector(v: &Value) -> Result<V, String> {
    Ok(V::from(numbers(v)?))
}

#[derive(Clone, Copy)]
pub(super) struct Transform([V; 4]);
impl Transform {
    pub const ID: Self = Self([V(1., 0., 0.), V::UP, V::FRONT, V::ZERO]);
    pub fn direction(self, p: V) -> V {
        self.0[0] * p.0 + self.0[1] * p.1 + self.0[2] * p.2
    }
    pub fn point(self, p: V) -> V {
        self.direction(p) + self.0[3]
    }
    pub fn mirrored(self) -> bool {
        self.0[0].dot(self.0[1].cross(self.0[2])) < 0.
    }
    pub fn normal(self, n: V) -> V {
        let [a, b, c, _] = self.0;
        let n = (b.cross(c) * n.0 + c.cross(a) * n.1 + a.cross(b) * n.2).unit();
        if self.mirrored() {
            -n
        } else {
            n
        }
    }
    pub fn compose(self, b: Self) -> Self {
        Self([
            self.direction(b.0[0]),
            self.direction(b.0[1]),
            self.direction(b.0[2]),
            self.point(b.0[3]),
        ])
    }
    pub fn node(n: &Value) -> Result<Self, String> {
        if let Some(m) = n.get("matrix") {
            let m = numbers::<16>(m)?;
            return Ok(Self(std::array::from_fn(|i| {
                V(m[4 * i], m[4 * i + 1], m[4 * i + 2])
            })));
        }
        let [x, y, z, w] = n
            .get("rotation")
            .map(numbers)
            .transpose()?
            .unwrap_or([0., 0., 0., 1.]);
        let s = n.get("scale").map(numbers).transpose()?.unwrap_or([1.; 3]);
        Ok(Self([
            V(
                1. - 2. * (y * y + z * z),
                2. * (x * y + w * z),
                2. * (x * z - w * y),
            ) * s[0],
            V(
                2. * (x * y - w * z),
                1. - 2. * (x * x + z * z),
                2. * (y * z + w * x),
            ) * s[1],
            V(
                2. * (x * z + w * y),
                2. * (y * z - w * x),
                1. - 2. * (x * x + y * y),
            ) * s[2],
            n.get("translation")
                .map(vector)
                .transpose()?
                .unwrap_or(V::ZERO),
        ]))
    }
}
