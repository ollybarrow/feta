//! All texture coordinates come from the surface in model space. Limit the
//! amplitude of frequencies too fine for a pixel to resolve in a moving shot.
use super::{Frame, World, V};
use crate::inspect::shade::Point;
use std::collections::BTreeMap;

#[derive(Clone, Copy)]
pub(super) enum Finish {
    Plain,
    Preserve,
    Leather,
    Rubber,
    Satin,
    Optical { center: V, radius: f32 },
}

pub(super) fn assign(
    world: &World,
    finishes: &BTreeMap<String, String>,
    protect: &[String],
) -> Result<Vec<Finish>, String> {
    let mut result = vec![Finish::Plain; world.tris.len()];
    for name in finishes.keys().chain(protect) {
        let mut nodes = world.meshes.iter().filter(|n| &n.name == name);
        let node = nodes
            .next()
            .ok_or_else(|| format!("unknown part {name:?}"))?;
        if nodes.next().is_some() {
            return Err(format!("ambiguous part {name:?}"));
        }
        let finish = match finishes.get(name).map(String::as_str) {
            Some(_) if protect.contains(name) => {
                return Err(format!("cannot change protected part {name:?}"))
            }
            None => Finish::Preserve,
            Some("leather") => Finish::Leather,
            Some("satin") => Finish::Satin,
            Some("rubber") => Finish::Rubber,
            Some("optical") => {
                let (center, half) = super::super::framing::extent(world, Some(name))?;
                let mut axes = half.array();
                axes.sort_by(f32::total_cmp);
                if axes[1] < 1e-9 {
                    return Err("expected a lens surface".into());
                }
                Finish::Optical {
                    center,
                    radius: axes[1],
                }
            }
            Some(v) => return Err(format!("unknown finish {v:?}")),
        };
        result[node.triangles.clone()].fill(finish);
    }
    Ok(result)
}

fn hash(x: i32, y: i32) -> f32 {
    let mut k = (x as u32).wrapping_mul(0xadb4a92d) ^ (y as u32).wrapping_mul(0x961345d3);
    k = (k ^ (k >> 15)).wrapping_mul(0x85ebca6b);
    ((k ^ (k >> 16)) & 65535) as f32 * (1. / 65536.)
}

// Return the closest pore vector, plus the distance to the nearest crease.
fn cells(x: f32, y: f32) -> (f32, f32, f32) {
    let (i, j) = (x.floor() as i32, y.floor() as i32);
    let (mut best, mut runner, mut dir) = (5.0f32, 5.0f32, (0., 0.));
    for u in i.saturating_sub(1)..=i.saturating_add(1) {
        for v in j.saturating_sub(1)..=j.saturating_add(1) {
            let dx = u as f32 + 0.1 + 0.8 * hash(u, v) - x;
            let dy = v as f32 + 0.1 + 0.8 * hash(v, !u) - y;
            let d = dx * dx + dy * dy;
            if d < best {
                runner = best;
                best = d;
                dir = (dx, dy);
            } else {
                runner = runner.min(d);
            }
        }
    }
    (dir.0, dir.1, runner.sqrt() - best.sqrt())
}

// Barycentric coordinates identify the same material point after articulation.
// Express the normal in the first pose, then carry the grain back to this pose.
pub(super) fn sample(
    frame: &Frame<'_>,
    id: usize,
    b: [f32; 3],
    hit: &Point,
    kind: Finish,
    pixel: f32,
) -> (V, V, f32) {
    let Some(rest) = frame.rest.filter(|_| !matches!(kind, Finish::Plain)) else {
        let (n, grain) = surface(hit.p, hit.n, kind, pixel);
        return (hit.p, n, grain);
    };
    let [a, c, d] = rest.tris[id].ids.map(|i| rest.verts[i as usize].p);
    let p = a * b[0] + c * b[1] + d * b[2];
    if matches!(kind, Finish::Optical { .. }) {
        return (p, hit.n, 1.);
    }
    if p.array() == hit.p.array() {
        let (n, grain) = surface(p, hit.n, kind, pixel);
        return (p, n, grain);
    }
    let basis = |world: &World| {
        let tri = &world.tris[id];
        let [a, b, _] = tri.ids.map(|i| world.verts[i as usize].p);
        let u = (b - a).unit();
        [u, tri.face.cross(u), tri.face]
    };
    let rotate = |v: V, from: [V; 3], to: [V; 3]| {
        to[0] * v.dot(from[0]) + to[1] * v.dot(from[1]) + to[2] * v.dot(from[2])
    };
    let (source, now) = (basis(rest), basis(frame.world));
    let (n, grain) = surface(p, rotate(hit.n, now, source), kind, pixel);
    (p, rotate(n, source, now).unit(), grain)
}

fn surface(p: V, n: V, kind: Finish, pixel: f32) -> (V, f32) {
    let (u, v, a, b) = if n.1.abs() > 0.8 {
        (p.0, p.2, V(1., 0., 0.), V::FRONT)
    } else if n.0.abs() > 0.8 {
        (p.2, p.1, V::FRONT, V::UP)
    } else {
        (p.0, p.1, V(1., 0., 0.), V::UP)
    };
    let noise = hash((u * 21000.).floor() as i32, (v * 21000.).floor() as i32) - 0.5;
    let fine = (0.000055 / pixel).min(1.);
    match kind {
        Finish::Leather => {
            let (x, y, d) = cells(1100. * u + 210. * v, 1600. * v - 280. * u);
            let strength = (0.00022 / pixel).min(1.);
            let ridge = (d * 5.).min(1.);
            let bump = (a * x + b * y) * (0.28 * strength * (1.6 - ridge))
                + (a + b) * (noise * 0.17 * fine);
            (
                (n - bump).unit(),
                1. + strength * (ridge - 0.75) * 0.62 + noise * 0.19 * fine,
            )
        }
        Finish::Satin | Finish::Rubber => {
            let brushed = if matches!(kind, Finish::Satin) {
                hash((u * 380.).floor() as i32, (v * 18000.).floor() as i32) - 0.5
            } else {
                noise
            };
            let grain = (noise + brushed) * fine;
            (
                (n + b * (grain * 0.12) + a * (noise * 0.075 * fine)).unit(),
                1. + grain * 0.15,
            )
        }
        _ => (n, 1.),
    }
}
