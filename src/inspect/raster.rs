mod shadow;
use super::{
    camera::Camera,
    geometry::{Tri, World},
    image::{over, Image},
    material::Alpha,
    math::V,
    shade::{shade, Lights},
    Background,
};
pub(super) use shadow::Shadow;

pub(super) const BACKGROUND: [u8; 4] = [78, 90, 103, 255];

mod triangle;
use triangle::raster;
#[derive(Clone, Copy)]
pub(super) struct Hit {
    pub(super) tri: u32,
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
    paint(
        world,
        cam,
        [w, h],
        background,
        |id, b, ao| shade(world, l, shadow, cam, &world.tris[id], b, ao),
        |_, _, _| {},
    )
}

pub(super) fn paint(
    world: &World,
    cam: Camera,
    [w, h]: [usize; 2],
    background: Background,
    paint: impl Fn(usize, [f32; 3], f32) -> [u8; 4],
    post: impl FnOnce(&mut Image, &[f32], &[Hit]),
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
        image.pixels[i] = paint(hit.tri as usize, hit.weights, 1. - 0.035 * occ);
    }
    post(&mut image, &depths, &hits);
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
                let color = paint(j, b, 1.);
                image.pixels[i] = over(image.pixels[i], color, a);
            },
        )
    }
    image
}
