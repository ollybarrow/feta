use super::{cross, dot, sub, unit, Body, Point, Vec3, AA, FIT};

pub(super) struct Camera {
    axes: [Vec3; 3],
    center: Vec3,
    scale: f64,
    page: Point,
}

impl Camera {
    pub fn fit(
        bodies: &[Body<'_>],
        size: [usize; 2],
        view: [f32; 3],
        scale: Option<f32>,
    ) -> Result<Self, String> {
        let eye = unit(view.map(f64::from)).ok_or("expected a nonzero guide view direction")?;
        let right = unit([eye[2], 0., -eye[0]]).unwrap_or([1., 0., 0.]);
        // Pixel Y increases downwards. At the top pole -Z points up the page.
        let axes = [right, cross(right, eye), eye];
        let mut min = [f64::INFINITY; 3];
        let mut max = [f64::NEG_INFINITY; 3];
        let mut triangles = 0;
        for body in bodies {
            let mesh = body.mesh;
            if mesh.indices.is_empty()
                || !mesh.indices.len().is_multiple_of(3)
                || mesh
                    .indices
                    .iter()
                    .any(|&i| i as usize >= mesh.positions.len())
            {
                return Err(format!("expected indexed triangles for {}", mesh.name));
            }
            triangles += mesh.indices.len() / 3;
            if triangles > 3_000_000 || mesh.positions.len() > 5_000_000 {
                return Err("too many triangles or vertices in one guide panel".into());
            }
            let shift = axes.map(|axis| dot(axis, offset(body)));
            // Reserve space for the destination as well as the moving object.
            for &v in &mesh.positions {
                let p = v.map(f64::from);
                if !dot(p, p).is_finite() || !dot(shift, shift).is_finite() {
                    return Err("expected finite guide coordinates".into());
                }
                for i in 0..3 {
                    let x = dot(p, axes[i]);
                    min[i] = min[i].min(x + shift[i].min(0.));
                    max[i] = max[i].max(x + shift[i].max(0.));
                }
            }
        }
        let page = size.map(|n| n as f64 * 0.5);
        let span = sub(max, min);
        let fit = (size[0] as f64 / span[0]).min(size[1] as f64 / span[1]);
        // A front-on box may fill all four corners. Reserve at least
        // one pair of clear margins for its label on a full-size panel.
        let mut auto = fit * FIT;
        if size[0].min(size[1]) >= 320 {
            let sides = (size[0] - 152) as f64 / span[0];
            let ends = (size[1] - 120) as f64 / span[1];
            auto = auto.min(sides.max(ends));
        }
        let scale = scale.map_or(auto, f64::from);
        if !(fit.is_finite() && scale > 0. && scale <= fit) {
            return Err("guide bodies do not fit the chosen scale and view".into());
        }
        Ok(Self {
            axes,
            center: std::array::from_fn(|i| (max[i] + min[i]) * 0.5),
            scale,
            page,
        })
    }

    pub fn vertical(&self) -> Vec3 {
        self.axes.map(|axis| axis[1])
    }

    pub fn motion(&self, body: &Body) -> Result<Point, String> {
        let d = offset(body);
        let delta = [self.axes[0], self.axes[1]].map(|axis| -dot(d, axis) * self.scale);
        if d != [0.; 3] && delta[0].hypot(delta[1]) < 12. {
            return Err(format!(
                "move of {} is hard to see, change view or increase offset",
                body.mesh.name
            ));
        }
        Ok(delta)
    }

    pub fn vertices(&self, body: &Body) -> Vec<Vec3> {
        let shift = self.axes.map(|axis| dot(axis, offset(body)));
        let origin = [self.page[0], self.page[1], 0.];
        body.mesh
            .positions
            .iter()
            .map(|&v| {
                let p = v.map(f64::from);
                std::array::from_fn(|i| {
                    let world = dot(p, self.axes[i]) - self.center[i] + shift[i];
                    (origin[i] + world * self.scale) * AA as f64
                })
            })
            .collect()
    }
}

fn offset(body: &Body) -> Vec3 {
    body.offset_mm.map(|v| f64::from(v) / 1000.)
}
