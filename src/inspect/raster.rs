use super::{
    camera::Camera,
    geometry::{Tri, World},
    image::{over, Image},
    material::Alpha,
    math::V,
    shade::{shade, Lights},
    Background,
};

pub(super) const BACKGROUND: [u8; 4] = [78, 90, 103, 255];

// Adjacent translucent triangles must cover their shared edge exactly once.
// Edge functions relative to the sample have opposite signs in the two
// triangles. For a tie, assign the edge to just one direction of traversal.
fn half_open(p: [V; 3], x: i32, y: i32, positive: bool) -> bool {
    let [a, b, c] = p.map(|v| {
        (
            f64::from(v.0) - (f64::from(x) + 0.5),
            f64::from(v.1) - (f64::from(y) + 0.5),
        )
    });
    [(a, b), (b, c), (c, a)].into_iter().all(|(s, e)| {
        let edge = s.0 * e.1 - s.1 * e.0;
        let inside = if edge == 0. { s < e } else { edge > 0. };
        inside == positive
    })
}

fn raster<F: FnMut(usize, f32, [f32; 3])>(p: [V; 3], w: usize, h: usize, blend: bool, mut put: F) {
    let [a, b, c] = p;
    let ab = b - a;
    let ac = c - a;
    let area = ab.0 * ac.1 - ab.1 * ac.0;
    if !area.is_finite() || area.abs() < 1e-7 {
        return;
    }
    let (x0, x1, y0, y1) = (
        (a.0.min(b.0).min(c.0) - 0.5).ceil().max(0.) as i32,
        (a.0.max(b.0).max(c.0) - 0.5).floor().min(w as f32 - 1.) as i32,
        (a.1.min(b.1).min(c.1) - 0.5).ceil().max(0.) as i32,
        (a.1.max(b.1).max(c.1) - 0.5).floor().min(h as f32 - 1.) as i32,
    );
    if x1 < x0 || y1 < y0 {
        return;
    }
    let inv = 1. / area;
    let dx = x0 as f32 + 0.5 - a.0;
    let db = ac.1 * inv;
    let dc = -ab.1 * inv;
    for y in y0..=y1 {
        let dy = y as f32 + 0.5 - a.1;
        let mut wb = (dx * ac.1 - dy * ac.0) * inv;
        let mut wc = (ab.0 * dy - ab.1 * dx) * inv;
        let row = y as usize * w;
        for x in x0..=x1 {
            let pixel = row + x as usize;
            let wa = 1. - wb - wc;
            let covered = if blend {
                half_open(p, x, y, area > 0.)
            } else {
                wa >= -1e-6 && wb >= -1e-6 && wc >= -1e-6
            };
            if covered {
                put(pixel, a.2 + wb * ab.2 + wc * ac.2, [wa, wb, wc])
            }
            wb += db;
            wc += dc;
        }
    }
}
pub(super) struct Shadow {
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
#[derive(Clone, Copy)]
struct Hit {
    tri: u32,
    weights: [f32; 3],
}
pub(super) fn texcoords(world: &World, t: &Tri, b: [f32; 3]) -> [[f32; 2]; 2] {
    let [p, q, r] = t.ids.map(|i| &world.verts[i as usize]);
    std::array::from_fn(|set| {
        std::array::from_fn(|k| b[0] * p.uv[set][k] + b[1] * q.uv[set][k] + b[2] * r.uv[set][k])
    })
}
pub(super) fn alpha(world: &World, t: &Tri, b: [f32; 3]) -> f32 {
    let m = &world.surface.materials[t.mat];
    let cv = t.ids.map(|i| world.verts[i as usize].color[3]);
    m.color[3]
        * (b[0] * cv[0] + b[1] * cv[1] + b[2] * cv[2])
        * m.base_map
            .map(|tex| world.surface.sample(tex, texcoords(world, t, b))[3])
            .unwrap_or(1.)
}
pub(super) fn render(
    world: &World,
    l: &Lights,
    shadow: &Shadow,
    cam: Camera,
    w: usize,
    h: usize,
    background: Background,
) -> Image {
    let points: Vec<_> = world.verts.iter().map(|v| cam.project(v.p, w, h)).collect();
    let mut depths = vec![f32::NEG_INFINITY; w * h];
    let mut hits = vec![
        Hit {
            tri: u32::MAX,
            weights: [0.; 3]
        };
        w * h
    ];
    let mut blended = Vec::new();
    for (j, t) in world.tris.iter().enumerate() {
        let m = &world.surface.materials[t.mat];
        if !m.double && t.face.dot(cam.toward) <= 0. {
            continue;
        }
        let p = t.ids.map(|i| points[i as usize]);
        if m.alpha == Alpha::Blend {
            blended.push(((p[0].2 + p[1].2 + p[2].2) / 3., j));
            continue;
        }
        raster(p, w, h, false, |i, z, b| {
            if z > depths[i] && (m.alpha != Alpha::Mask || alpha(world, t, b) >= m.cutoff) {
                depths[i] = z;
                hits[i] = Hit {
                    tri: j as u32,
                    weights: b,
                }
            }
        })
    }
    let mut image = Image::new(w, h, background.rgba(BACKGROUND));
    let scale = cam.width / w as f32;
    for (i, hit) in hits.iter().enumerate() {
        if hit.tri == u32::MAX {
            continue;
        }
        let mut occ = 0.;
        let x = (i % w) as i32;
        let y = (i / w) as i32;
        let face = world.tris[hit.tri as usize].face;
        let incidence = face.dot(cam.toward);
        let slope = scale / incidence.abs().max(0.15) * incidence.signum();
        let dzdx = -face.dot(cam.right) * slope;
        let dzdy = face.dot(cam.up) * slope;
        for (dx, dy) in [
            (-4, 0),
            (4, 0),
            (0, -4),
            (0, 4),
            (-9, -8),
            (9, -8),
            (-9, 8),
            (9, 8),
        ] {
            let (xx, yy) = (x + dx, y + dy);
            if xx < 0 || yy < 0 || xx >= w as i32 || yy >= h as i32 {
                continue;
            }
            let depth = depths[yy as usize * w + xx as usize] - depths[i];
            let dist = (dx.abs() + dy.abs()) as f32 * scale;
            let residual = depth - dx as f32 * dzdx - dy as f32 * dzdy;
            if depth > 0. && depth < 12. * dist && residual > dist * 0.45 {
                occ += ((residual / dist - 0.45) * 0.6).clamp(0., 1.)
            }
        }
        image.pixels[i] = shade(
            world,
            l,
            shadow,
            cam,
            &world.tris[hit.tri as usize],
            hit.weights,
            1. - 0.035 * occ,
        );
    }
    blended.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    for (_, j) in blended {
        let t = &world.tris[j];
        raster(
            t.ids.map(|i| points[i as usize]),
            w,
            h,
            background != Background::Studio,
            |i, z, b| {
                if z < depths[i] {
                    return;
                }
                let a = alpha(world, t, b).clamp(0., 1.);
                if a == 0. {
                    return;
                }
                let color = shade(world, l, shadow, cam, t, b, 1.);
                image.pixels[i] = over(image.pixels[i], color, a);
            },
        )
    }
    image
}
