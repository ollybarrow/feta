//! Fit the chosen part once across the entire camera path to avoid zoom oscillation.
use super::{Background, Camera, Shot, World, V};

pub(super) fn extent(world: &World, name: Option<&str>) -> Result<(V, V), String> {
    let mut lo = V(f32::INFINITY, f32::INFINITY, f32::INFINITY);
    let mut hi = -lo;
    let mut include = |p: V| {
        lo = lo.min(p);
        hi = hi.max(p);
    };
    if let Some(name) = name {
        let mut matches = world.meshes.iter().filter(|m| m.name == name);
        let node = matches
            .next()
            .ok_or_else(|| format!("unknown part {name:?}"))?;
        if matches.next().is_some() {
            return Err(format!("ambiguous part name {name:?}"));
        }
        for tri in &world.tris[node.triangles.clone()] {
            for i in tri.ids {
                include(world.verts[i as usize].p);
            }
        }
    } else {
        for vertex in &world.verts {
            include(vertex.p);
        }
    }
    Ok(((hi + lo) * 0.5, (hi - lo) * 0.5))
}

fn radius(half: V, axis: V) -> f32 {
    half.dot(V(axis.0.abs(), axis.1.abs(), axis.2.abs()))
}

pub(super) fn append(
    frames: &mut Vec<(Camera, Background)>,
    world: &World,
    shot: &Shot,
    aspect: f32,
) -> Result<(), String> {
    let (center, half) = extent(world, shot.focus.as_deref())?;
    let background = shot.background.parse()?;
    let first = frames.len();
    let mut width = 0_f32;
    for i in 0..shot.frames {
        let [yaw, pitch, zoom] = shot.key(i);
        let (sy, cy) = yaw.to_radians().sin_cos();
        let (sp, cp) = pitch.to_radians().sin_cos();
        let dir = V(sy * cp, sp, cy * cp);
        let camera = Camera::new(dir, V::UP, center, 1. / zoom)?;
        let horizontal = radius(half, camera.right);
        let vertical = radius(half, camera.up) * aspect;
        width = width.max(horizontal.max(vertical) * 2.16);
        frames.push((camera, background));
    }
    let [x, y] = shot.anchor;
    for (cam, _) in &mut frames[first..] {
        cam.width *= width;
        cam.focus = center
            + cam.right * ((0.5 - x) * cam.width)
            + cam.up * ((y - 0.5) * cam.width / aspect);
        if !cam.width.is_finite() || cam.width < 1e-10 || !cam.focus.finite() {
            return Err("invalid framing bounds".into());
        }
    }
    Ok(())
}
