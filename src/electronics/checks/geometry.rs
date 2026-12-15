//! A pad or track is a rectangle swept by a disk. The core can also
//! degenerate to a segment (oval and track) or a point (round pad).
type P = [f64; 2];

fn dot(a: P, b: P) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn minus(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1]]
}

#[derive(Clone, Copy)]
pub(super) struct Frame {
    center: P,
    axes: [P; 2],
}

impl Frame {
    pub fn new(center: P, degrees: f64) -> Self {
        let (s, c) = degrees.to_radians().sin_cos();
        Self {
            center,
            axes: [[c, -s], [s, c]],
        }
    }

    pub fn offset(self, [x, y]: P) -> Self {
        let center =
            std::array::from_fn(|i| self.center[i] + x * self.axes[0][i] + y * self.axes[1][i]);
        Self { center, ..self }
    }

    pub fn land(self, [w, h]: P, rounded: bool) -> Shape {
        let r = if rounded { w.min(h) * 0.5 } else { 0. };
        Shape {
            frame: self,
            half: [w * 0.5 - r, h * 0.5 - r],
            radius: r,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Shape {
    frame: Frame,
    half: P,
    radius: f64,
}

impl Shape {
    pub fn trace(a: P, b: P, width: f64) -> Result<Self, String> {
        let [x, y] = minus(b, a);
        let len = x.hypot(y);
        if len <= 0. {
            return Err("zero-length PCB trace segment".into());
        }
        let center = [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5];
        let axes = [[x / len, y / len], [-y / len, x / len]];
        Ok(Self {
            frame: Frame { center, axes },
            half: [len * 0.5, 0.],
            radius: width * 0.5,
        })
    }

    fn support(self, axis: P) -> f64 {
        let [u, v] = self.frame.axes;
        self.half[0] * dot(u, axis).abs() + self.half[1] * dot(v, axis).abs()
    }

    pub fn bounds(self) -> [P; 2] {
        let x = self.support([1., 0.]) + self.radius;
        let y = self.support([0., 1.]) + self.radius;
        let [u, v] = self.frame.center;
        [[u - x, v - y], [u + x, v + y]]
    }

    fn vertex_distance_squared(self, to: Self) -> f64 {
        let mut best = f64::INFINITY;
        let [hx, hy] = self.half;
        for dx in [-hx, hx] {
            for dy in [-hy, hy] {
                let d = minus(self.frame.offset([dx, dy]).center, to.frame.center);
                let [x, y] = to.frame.axes;
                let a = (dot(d, x).abs() - to.half[0]).max(0.);
                let b = (dot(d, y).abs() - to.half[1]).max(0.);
                best = best.min(a * a + b * b);
            }
        }
        best
    }

    /// For intersecting cores use separating axes. Otherwise a closest pair
    /// includes at least one core vertex, even for parallel edges.
    pub fn gap(self, other: Self) -> f64 {
        let delta = minus(self.frame.center, other.frame.center);
        let mut distance = f64::NEG_INFINITY;
        for axis in self.frame.axes.into_iter().chain(other.frame.axes) {
            distance =
                distance.max(dot(delta, axis).abs() - self.support(axis) - other.support(axis));
        }
        if distance > 0. {
            distance = self
                .vertex_distance_squared(other)
                .min(other.vertex_distance_squared(self))
                .sqrt();
        }
        distance - self.radius - other.radius
    }
}
