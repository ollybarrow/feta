use super::{
    camera::Camera,
    geometry::{Tri, World},
    math::V,
    raster::{texcoords, Shadow},
};
pub(super) struct Lights {
    pub up: V,
    pub key: V,
    pub fill: V,
    pub rim: V,
}
impl Lights {
    pub fn new(front: V, up: V, side: V) -> Self {
        Self {
            up,
            key: (front * 0.65 + side * 0.65 + up).unit(),
            fill: (side * 0.75 - front * 0.5 + up * 0.45).unit(),
            rim: (up * 0.95 - side * 0.65 - front * 0.72).unit(),
        }
    }
}
fn linear(s: f32) -> f32 {
    if s <= 0.04045 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    }
}
fn display(v: f32) -> u8 {
    let x = v.max(0.);
    let s = (x * (2.51 * x + 0.03) / (x * (2.43 * x + 0.59) + 0.14)).clamp(0., 1.);
    let y = if s <= 0.0031308 {
        s * 12.92
    } else {
        1.055 * s.powf(1. / 2.4) - 0.055
    };
    (y * 255.).round() as u8
}
pub(super) fn shade(
    w: &World,
    l: &Lights,
    shadow: &Shadow,
    cam: Camera,
    t: &Tri,
    b: [f32; 3],
    ao: f32,
) -> [u8; 4] {
    let m = &w.surface.materials[t.mat];
    let [a, c, d] = t.ids.map(|i| &w.verts[i as usize]);
    let interp = |v: [V; 3]| v[0] * b[0] + v[1] * b[1] + v[2] * b[2];
    let uv = texcoords(w, t, b);
    let sample =
        |map: Option<super::material::Map>| map.map(|k| w.surface.sample(k, uv)).unwrap_or([1.; 4]);
    let tex = sample(m.base_map);
    let base: [f32; 3] = std::array::from_fn(|i| {
        (m.color[i] * linear(tex[i]) * (a.color[i] * b[0] + c.color[i] * b[1] + d.color[i] * b[2]))
            .max(0.)
    });
    let mut n = interp([a.n, c.n, d.n]).unit();
    if n.dot(n) < 0.5 {
        n = t.face
    }
    if let Some(map) = m.normal_map {
        let s = w.surface.sample(map, uv);
        let supplied = interp([a, c, d].map(|v| V(v.tangent[0], v.tangent[1], v.tangent[2])));
        let (dir, hand) = if supplied.dot(supplied) > 1e-8 {
            (supplied, a.tangent[3])
        } else {
            (t.tangent, t.handed)
        };
        let tangent = (dir - n * n.dot(dir)).unit();
        if tangent.dot(tangent) > 0.5 {
            let binormal = n.cross(tangent) * hand;
            n = (tangent * ((2. * s[0] - 1.) * m.normal_strength)
                + binormal * ((2. * s[1] - 1.) * m.normal_strength)
                + n * (2. * s[2] - 1.))
                .unit()
        }
    }
    if m.double && n.dot(cam.toward) < 0. {
        n = -n
    }
    let p = interp([a.p, c.p, d.p]);
    let mr = sample(m.mr_map);
    let rough = (m.rough * mr[1]).clamp(0.045, 1.);
    let metal = (m.metal * mr[2]).clamp(0., 1.);
    let emission = sample(m.emissive_map);
    let ndv = n.dot(cam.toward).clamp(0., 1.);
    let refl = n * (2. * ndv) - cam.toward;
    let vis = shadow.visibility(p, t.face);
    let diffuse = (0.18 + 0.16 * (0.5 + 0.5 * n.dot(l.up))) * ao
        + 0.84 * n.dot(l.key).max(0.) * (0.17 + 0.83 * vis)
        + 0.22 * n.dot(l.fill).max(0.)
        + 0.33 * n.dot(l.rim).max(0.);
    // Broad reflected softboxes and a darker studio floor separate polished and matte materials.
    let power = 3. + 43. * (1. - rough).powi(2);
    let env = 0.065
        + 0.24 * (0.5 + 0.5 * refl.dot(l.up))
        + 1.6 * refl.dot(l.key).max(0.).powf(power) * (0.35 + 0.65 * vis)
        + 0.95 * refl.dot(l.fill).max(0.).powf(power * 0.55)
        + 2.4 * refl.dot(l.rim).max(0.).powf(power * 0.75);
    let fresnel = (1. - ndv).powi(5) * (1. - rough * 0.75);
    let mut rgb = [0, 0, 0, 255];
    for i in 0..3 {
        let f0 = 0.04 * (1. - metal) + base[i] * metal;
        let spec = (f0 + (1. - f0) * fresnel) * env * (1. - rough * 0.23) * ao;
        let radiance = if m.unlit {
            base[i]
        } else {
            base[i] * (1. - metal) * (1. - 0.35 * fresnel) * diffuse + spec
        };
        rgb[i] = display(radiance + m.emissive[i] * linear(emission[i]))
    }
    rgb
}
