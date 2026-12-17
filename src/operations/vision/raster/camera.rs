use super::{Frame, Mesh, Result};
use crate::model::math::{add, cross, dot, scale, sub, unit, V};

pub(super) struct Camera {
    axes: [V; 3],
    pub(super) center: V,
    size: usize,
    pub(super) width: f64,
    pub(super) clipped: bool,
}

fn axes(view: &str) -> Result<[V; 3]> {
    let (eye, up) = match view {
        "front" => ([0., 0., 1.], [0., 1., 0.]),
        "rear" => ([0., 0., -1.], [0., 1., 0.]),
        "top" => ([0., 1., 0.], [0., 0., -1.]),
        "bottom" => ([0., -1., 0.], [0., 0., 1.]),
        "side" => ([1., 0., 0.], [0., 1., 0.]),
        "left" => ([-1., 0., 0.], [0., 1., 0.]),
        "iso" => (unit([1.; 3]).unwrap(), [0., 1., 0.]),
        _ => return Err(format!("unknown camera {view:?}").into()),
    };
    let right = unit(cross(up, eye)).unwrap();
    Ok([right, cross(eye, right), eye])
}

impl Camera {
    pub(super) fn new(
        meshes: &[&Mesh],
        view: &str,
        size: usize,
        margin: usize,
        frame: Frame,
    ) -> Result<Self> {
        let axes = axes(view)?;
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        for m in meshes {
            for &index in &m.indices {
                let point = m.positions[index as usize].map(f64::from);
                for k in 0..3 {
                    let x = dot(point, axes[k]);
                    lo[k] = lo[k].min(x);
                    hi[k] = hi[k].max(x);
                }
            }
        }
        let mid = scale(add(lo, hi), 0.5);
        let center = frame.target.unwrap_or_else(|| {
            add(
                add(scale(axes[0], mid[0]), scale(axes[1], mid[1])),
                scale(axes[2], mid[2]),
            )
        });
        let fill = 0.88_f64.min((size - 2 * margin) as f64 / size as f64);
        let width = frame
            .width
            .unwrap_or_else(|| (hi[0] - lo[0]).max(hi[1] - lo[1]) / fill);
        if width <= 0. || !width.is_finite() {
            return Err(format!("scene has no extent in {view}").into());
        }
        let clipped = (0..2).any(|k| {
            let c = dot(center, axes[k]);
            lo[k] < c - width * 0.5 || hi[k] > c + width * 0.5
        });
        Ok(Self {
            axes,
            center,
            size,
            width,
            clipped,
        })
    }

    pub(super) fn project(&self, p: [f32; 3]) -> V {
        let point = sub(p.map(f64::from), self.center);
        let mid = self.size as f64 / 2.;
        let k = self.size as f64 / self.width;
        [
            mid + k * dot(point, self.axes[0]),
            mid - k * dot(point, self.axes[1]),
            dot(point, self.axes[2]),
        ]
    }
}

impl Camera {
    /// Inverse of project at the centre of a specific pixel.
    pub(super) fn world(&self, x: usize, y: usize, depth: f64) -> V {
        let mid = self.size as f64 / 2.;
        let scale_px = self.width / self.size as f64;
        let right = scale(self.axes[0], (x as f64 + 0.5 - mid) * scale_px);
        let up = scale(self.axes[1], (mid - y as f64 - 0.5) * scale_px);
        add(add(self.center, scale(self.axes[2], depth)), add(right, up))
    }

    pub(super) fn clips(&self, mesh: &Mesh) -> bool {
        // Diagnostic bounds allow one f32 epsilon of the frame width for
        // mesh quantisation. The existing inspect_views test stays strict.
        let half = self.width * (0.5 + f64::from(f32::EPSILON));
        self.clipped
            && self.axes[..2].iter().any(|&axis| {
                let c = dot(self.center, axis);
                mesh.indices.iter().any(|&i| {
                    let v = dot(mesh.positions[i as usize].map(f64::from), axis);
                    v < c - half || v > c + half
                })
            })
    }

    pub(super) fn illumination(&self, normal: V) -> f64 {
        let [right, up, eye] = self.axes;
        let diffuse = -0.4 * dot(normal, right) + 0.7 * dot(normal, up) + 0.59 * dot(normal, eye);
        0.42 + 0.58 * diffuse.max(0.)
    }
}
