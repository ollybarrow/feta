use super::{raster, Alpha, Camera, World, V};

pub(in crate::inspect) struct Shadow {
    cam: Camera,
    depth: Vec<f32>,
    bias: f32,
}
const SHADOW: usize = 1024;
impl Shadow {
    pub fn new(world: &World, toward: V, up: V) -> Result<Self, String> {
        let cam = Camera::fit(world, toward, up, 1.)?;
        let points: Vec<_> = world
            .verts
            .iter()
            .map(|v| cam.project(v.p, SHADOW, SHADOW))
            .collect();
        let mut depth = vec![f32::NEG_INFINITY; SHADOW * SHADOW];
        for t in &world.tris {
            if world.surface.materials[t.mat].alpha != Alpha::Opaque {
                continue;
            }
            raster(
                t.ids.map(|i| points[i as usize]),
                SHADOW,
                SHADOW,
                false,
                |i, z, _| depth[i] = depth[i].max(z),
            )
        }
        Ok(Self {
            cam,
            depth,
            bias: cam.width / SHADOW as f32 * 1.4,
        })
    }
    /// Filter the studio key over a fixed disk on the receiver plane. A
    /// constant pattern in light space avoids frame-to-frame sampling noise.
    pub fn soft(&self, p: V, n: V) -> f32 {
        const DISK: [(i32, i32); 25] = [
            (0, 0),
            (-4, 3),
            (1, -6),
            (5, 6),
            (-9, -2),
            (9, -6),
            (-3, 11),
            (-6, -11),
            (13, 5),
            (-14, 6),
            (7, -14),
            (5, 16),
            (-15, -9),
            (18, -4),
            (-11, 16),
            (-3, -20),
            (16, 13),
            (-22, 1),
            (16, -16),
            (-1, 23),
            (-15, -18),
            (24, 3),
            (-20, 15),
            (5, -25),
            (14, 22),
        ];
        let v = self.cam.project(p, SHADOW, SHADOW);
        let cos = n.dot(self.cam.toward);
        if cos.abs() < 0.18 {
            return self.visibility(p, n);
        }
        let slope = self.cam.width / SHADOW as f32 / cos;
        let dx = -n.dot(self.cam.right) * slope;
        let dy = n.dot(self.cam.up) * slope;
        let mut blocked = 0.;
        for (u, t) in DISK {
            let (x, y) = (v.0 as i32 + u, v.1 as i32 + t);
            if !(0..SHADOW as i32).contains(&x) || !(0..SHADOW as i32).contains(&y) {
                continue;
            }
            let plane = v.2 + (x as f32 + 0.5 - v.0) * dx + (y as f32 + 0.5 - v.1) * dy;
            let delta = self.depth[y as usize * SHADOW + x as usize] - plane;
            blocked += (delta / self.bias - 1.).clamp(0., 1.);
        }
        1. - blocked / DISK.len() as f32
    }
    pub fn visibility(&self, p: V, n: V) -> f32 {
        let v = self.cam.project(p, SHADOW, SHADOW);
        if !(2.0..SHADOW as f32 - 2.).contains(&v.0) || !(2.0..SHADOW as f32 - 2.).contains(&v.1) {
            return 1.;
        }
        // Compare each shadow-map tap to the receiver plane at its own pixel center.
        // At grazing angles a single center depth would let a curved shell shadow itself.
        let incidence = n.dot(self.cam.toward);
        let slope =
            self.cam.width / SHADOW as f32 / incidence.abs().max(0.035) * incidence.signum();
        let dzdx = -n.dot(self.cam.right) * slope;
        let dzdy = n.dot(self.cam.up) * slope;
        let mut lit = 0.;
        for (dy, wy) in [(-1, 1.), (0, 2.), (1, 1.)] {
            for (dx, wx) in [(-1, 1.), (0, 2.), (1, 1.)] {
                let x = v.0 as i32 + dx;
                let y = v.1 as i32 + dy;
                let plane = v.2 + (x as f32 + 0.5 - v.0) * dzdx + (y as f32 + 0.5 - v.1) * dzdy;
                if self.depth[y as usize * SHADOW + x as usize] <= plane + self.bias {
                    lit += wx * wy
                }
            }
        }
        lit / 16.
    }
}
