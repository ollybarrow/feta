use super::{bounds, sheet, Camera, Lights, PartBounds, Shadow, Studio, World, V};
use std::{collections::HashSet, path::Path};

const WIDTH: usize = 800;
const HEIGHT: usize = 480;
const SIDE: V = V(1., 0., 0.);

#[derive(Clone, Copy)]
struct Region {
    lo: V,
    hi: V,
}

impl Region {
    fn new(part: &PartBounds) -> Self {
        Self {
            lo: V::from(part.min),
            hi: V::from(part.max),
        }
    }

    fn center(self) -> V {
        self.lo + (self.hi - self.lo) * 0.5
    }

    fn union(self, other: Self) -> Self {
        Self {
            lo: self.lo.min(other.lo),
            hi: self.hi.max(other.hi),
        }
    }

    fn footprint(self) -> f32 {
        let span = self.hi - self.lo;
        span.0.max(span.2)
    }

    // Leave room above the supports for their connections to the parent structure.
    fn attachments(mut self) -> Self {
        self.hi.1 += (self.hi.1 - self.lo.1).max(self.footprint() * 0.12);
        self
    }

    fn camera(self, toward: V, up: V) -> Result<Camera, String> {
        let mut camera = Camera::new(toward, up, self.center(), 1.)?;
        let size = self.hi - self.lo;
        let projected = |v: V| V(v.0.abs(), v.1.abs(), v.2.abs()).dot(size);
        let span = projected(camera.right).max(projected(camera.up) * WIDTH as f32 / HEIGHT as f32);
        camera.width = span * 1.18;
        if !camera.width.is_finite() || camera.width <= 0. {
            return Err("support assembly has invalid projected extent".into());
        }
        Ok(camera)
    }
}

// Pick a dense neighborhood for the close-ups without relying on names or part order.
// Prefer the exposed side when both halves of a symmetric assembly have equal populations.
fn cluster(parts: &[Region]) -> Region {
    let mut sizes: Vec<_> = parts.iter().map(|p| p.footprint()).collect();
    sizes.sort_unstable_by(f32::total_cmp);
    let radius = sizes[sizes.len() / 2] * 2.25;
    let mut best = parts[0];
    let mut count = 0;
    for seed in parts.iter().step_by(parts.len().div_ceil(512)) {
        let mut group = *seed;
        let mut n = 0;
        for p in parts {
            let d = p.center() - seed.center();
            if d.0.hypot(d.2) <= radius {
                group = group.union(*p);
                n += 1;
            }
        }
        if n > count || (n == count && group.center().0 > best.center().0) {
            best = group;
            count = n;
        }
    }
    best
}

/// Render a native contact sheet for named supports in the context of the complete GLB.
/// Uses Y up and Z forward. Other geometry stays visible to reveal gaps and occlusions.
pub fn support_views(model: &Path, output_png: &Path, names: &[String]) -> Result<(), String> {
    let world = World::open(model)?;
    let selected: HashSet<_> = names.iter().map(String::as_str).collect();
    let parts: Vec<_> = bounds::measure(&world)?
        .iter()
        .filter(|p| selected.contains(p.name.as_str()))
        .map(Region::new)
        .collect();
    let all = parts
        .iter()
        .copied()
        .reduce(Region::union)
        .ok_or("no matching support nodes")?;
    let detail = cluster(&parts).attachments();
    let span = all.hi - all.lo;
    let plan_up = if span.2 >= span.0 { SIDE } else { V::FRONT };
    let lights = Lights::new(V::FRONT, -V::UP, SIDE);
    let shadow = Shadow::new(&world, lights.key, V::UP)?;
    let studio = Studio {
        world,
        lights,
        shadow,
        background: super::Background::Studio,
    };
    let cameras = [
        ("Supports - underside", all.camera(-V::UP, plan_up)?),
        (
            "Supports - low oblique",
            all.attachments().camera(V(1., -0.26, 0.58), V::UP)?,
        ),
        ("Attachment - side", detail.camera(SIDE, V::UP)?),
        (
            "Attachment - rear oblique",
            detail.camera(V(0.74, -0.26, -1.), V::UP)?,
        ),
    ];
    let frames = cameras.map(|(label, cam)| (studio.draw(cam, WIDTH, HEIGHT), label));
    let panels: Vec<_> = frames.iter().map(|(im, label)| (im, *label)).collect();
    sheet(&panels, WIDTH, HEIGHT).save(output_png)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_exposed_cluster_with_headroom_and_full_projected_extents() {
        let foot = |x, z| Region {
            lo: V(x, 0., z),
            hi: V(x + 0.5, 1., z + 1.),
        };
        let parts = [
            foot(0., 15.),
            foot(3., 2.),
            foot(-3.5, 0.),
            foot(3., 0.),
            foot(-3.5, 2.),
        ];
        let detail = cluster(&parts).attachments();
        assert_eq!(detail.lo.array(), [3., 0., 0.]);
        assert_eq!(detail.hi.array(), [3.5, 2., 3.]);
        let cam = detail.camera(V(0.74, -0.26, -1.), V::UP).unwrap();
        for x in [detail.lo.0, detail.hi.0] {
            for y in [detail.lo.1, detail.hi.1] {
                for z in [detail.lo.2, detail.hi.2] {
                    let p = cam.project(V(x, y, z), WIDTH, HEIGHT);
                    assert!((0.0..WIDTH as f32).contains(&p.0));
                    assert!((0.0..HEIGHT as f32).contains(&p.1));
                }
            }
        }
    }
}
