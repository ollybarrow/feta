use super::{Background, Camera, Image, Studio, World, V};
use crate::inspect::image::over;
pub(super) struct Floor {
    center: V,
    half: V,
    strength: f32,
}
impl Floor {
    pub(super) fn fit(world: &World) -> Self {
        Self::footprint(world.verts.iter().map(|v| v.p), world.size, None)
    }

    pub(super) fn follow(&self, world: &World, initial_size: f32) -> Self {
        Self::footprint(
            world.verts.iter().map(|v| v.p),
            initial_size,
            Some(self.center.1),
        )
    }

    // Track horizontal movement, but leave the floor at the initial contact
    // height. As a product rises its contact shadow should fade underneath it.
    fn footprint(points: impl Iterator<Item = V> + Clone, size: f32, ground: Option<f32>) -> Self {
        let y = points.clone().map(|v| v.1).fold(f32::INFINITY, f32::min);
        let floor = ground.unwrap_or(y);
        let mut lo = V(f32::INFINITY, f32::INFINITY, f32::INFINITY);
        let mut hi = -lo;
        for p in points {
            if p.1 < y + size * 0.026 {
                lo = lo.min(p);
                hi = hi.max(p);
            }
        }
        Self {
            center: V((lo.0 + hi.0) * 0.5, floor, (lo.2 + hi.2) * 0.5),
            half: ((hi - lo) * 0.5).max(V(size * 0.04, 0., size * 0.04)),
            strength: (1. - (y - floor) / (size * 0.12)).clamp(0., 1.),
        }
    }

    fn shadow(&self, point: V, view: V) -> f32 {
        if view.1 < 0.003 {
            return 1.;
        }
        let d = point - self.center;
        let floor = d - view * (d.1 / view.1);
        let x = (floor.0.abs() / self.half.0 - 0.84).max(0.);
        let z = (floor.2.abs() / self.half.2 - 0.75).max(0.);
        let dist = x * x * 3.0 + z * z * 0.38;
        1. - (0.48 / (1. + dist * 18.) + 0.39 / (1. + dist * 1.3))
            * (view.1 * 35.).min(1.)
            * self.strength
    }
}

#[cfg(test)]
#[test]
fn lifting_a_part_keeps_the_floor_fixed_and_fades_contact() {
    let level = |y| Floor::footprint([V(3., y, 0.), V(5., y, 0.)].into_iter(), 2., Some(0.));
    let p = V(4., 0., 0.);
    let raised = level(0.12);
    assert_eq!(raised.center.array(), p.array());
    assert!(raised.shadow(p, V::UP) > level(0.).shadow(p, V::UP));
    assert_eq!(level(0.3).shadow(p, V::UP), 1.);
}
impl Studio {
    pub(in crate::inspect::video) fn backdrop(
        &self,
        image: &mut Image,
        cam: Camera,
        bg: Background,
    ) {
        let step = cam.width / image.w as f32;
        let (w, h) = (image.w as f32, image.h as f32);
        for (row, pixels) in image.pixels.chunks_exact_mut(image.w).enumerate() {
            let y = (row as f32 + 0.5) / h;
            let center = cam.focus + cam.up * ((0.5 - y) * step * h);
            for (col, pixel) in pixels.iter_mut().enumerate() {
                if pixel[3] == 255 {
                    continue;
                }
                let color = if let Background::Solid(rgb) = bg {
                    [rgb[0], rgb[1], rgb[2], 255]
                } else {
                    let x = (col as f32 + 0.5) / w;
                    let p = center + cam.right * ((x - 0.5) * cam.width);
                    let shade = self.floor.shadow(p, cam.toward);
                    let spot = (1. - 2.7 * (x - 0.39).powi(2) - 1.55 * (y - 0.45).powi(2)).max(0.);
                    let base = if self.cinema {
                        V(5., 8., 16.)
                    } else {
                        V(14., 18., 26.)
                    };
                    let glow = if self.luxury {
                        V(53., 56., 63.)
                    } else {
                        V(49., 59., 73.)
                    };
                    let floor = (1. - ((y - 0.8) * 4.5).powi(2)).max(0.) * spot;
                    let c = (base + glow * (spot * spot + 0.21 * y + 0.65 * floor)) * shade;
                    [c.0 as u8, c.1 as u8, c.2 as u8, 255]
                };
                *pixel = over(color, *pixel, pixel[3] as f32 / 255.);
            }
        }
    }
}
