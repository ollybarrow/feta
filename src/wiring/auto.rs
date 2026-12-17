//! Deterministic best-first search over rounded, three-dimensional detours.
//! Obstacles stay in world coordinates. Only the new wire is allowed to move.
mod candidate;
use super::{
    clearance::{box_gap2, segment_gap2, Cable},
    route::{self, Route},
};
use crate::{
    collision::bvh::Bounds,
    model::{
        math::{dot, V},
        Mesh,
    },
};

#[cfg(test)]
mod tests;

pub(super) struct Request<'a> {
    pub start: V,
    pub start_exit: V,
    pub end: V,
    pub end_exit: V,
    pub lead: f64,
    pub bend: f64,
    pub diameter: f64,
    pub clearance: f64,
    pub obstacles: &'a [&'a Mesh],
    pub cables: &'a [Cable<'a>],
}

const MAX_PATHS: usize = 128;
const MAX_TESTS: usize = 4_000_000;

fn length(v: V) -> f64 {
    dot(v, v).sqrt()
}

#[derive(Clone, Copy)]
struct Block {
    bounds: Bounds,
    // An earlier wire is a capsule, not its enclosing box.
    axis: Option<[V; 2]>,
    gap: f64,
    limit2: f64,
}

struct Space {
    blocks: Vec<Block>,
    tests: usize,
}

impl Space {
    fn new(req: &Request<'_>) -> Self {
        let gap = req.diameter / 2. + req.clearance;
        let mut blocks = vec![];
        for mesh in req.obstacles {
            if !mesh.positions.is_empty() {
                let bounds = Bounds::of(
                    mesh.positions
                        .iter()
                        .map(|p| p.map(|v| f64::from(v) * 1000.)),
                );
                // Match the clearance check's tolerance for positions stored
                // as f32 metres, including pins exactly at the requested gap.
                let eps = (f64::from(f32::EPSILON) * bounds.magnitude()).min(1e-5);
                blocks.push(Block {
                    limit2: (gap - eps).powi(2),
                    bounds,
                    axis: None,
                    gap,
                });
            }
        }
        for cable in req.cables {
            for pair in cable.points.windows(2) {
                let axis = [pair[0], pair[1]];
                let gap = gap + cable.radius;
                blocks.push(Block {
                    limit2: (gap - 1e-9).powi(2),
                    bounds: Bounds::of(axis),
                    axis: Some(axis),
                    gap,
                });
            }
        }
        Self {
            blocks,
            tests: MAX_TESTS,
        }
    }

    /// Check the actual tessellated centre line including every arc chord.
    fn blocker(&mut self, points: &[V]) -> Result<Option<(Block, [V; 2])>, String> {
        for p in points.windows(2) {
            let [a, b] = [p[0], p[1]];
            let bounds = Bounds::of([a, b]);
            self.tests = self.tests.checked_sub(self.blocks.len()).ok_or(
                "automatic routing search budget exhausted. Supply via_mm guides or route this wire earlier.",
            )?;
            for &block in &self.blocks {
                if bounds.gap2(&block.bounds) >= block.limit2 {
                    continue;
                }
                let gap = match block.axis {
                    Some([c, d]) => segment_gap2(a, b, c, d),
                    None => box_gap2(a, b, block.bounds),
                };
                if gap < block.limit2 {
                    return Ok(Some((block, [a, b])));
                }
            }
        }
        Ok(None)
    }
}

pub(super) fn build(req: Request<'_>) -> Result<(Route, Vec<V>), String> {
    let fit = |guides: &[V]| {
        route::build(
            req.start,
            req.start_exit,
            req.end,
            req.end_exit,
            guides,
            req.lead,
            req.bend,
            req.diameter,
        )
    };
    let mut space = Space::new(&req);
    for p in [req.start, req.end] {
        if space.blocker(&[p, p])?.is_some() {
            return Err(
                "automatic routing cannot clear an endpoint. Check the pin position, jacket diameter and surrounding parts.".into(),
            );
        }
    }
    let direct = fit(&[]);
    if let Ok(path) = &direct {
        if space.blocker(&path.points)?.is_none() {
            return direct.map(|r| (r, vec![]));
        }
    }

    let mut queue = candidate::seeds(&req, direct.is_err());
    let mut fallback = None;
    for _ in 0..MAX_PATHS {
        let Some((i, _)) = queue
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| a.cost.total_cmp(&b.cost))
        else {
            break;
        };
        let candidate = queue.swap_remove(i);
        if candidate
            .guides
            .iter()
            .flatten()
            .any(|x| x.abs() > 10_000_000.)
        {
            continue;
        }
        let Ok(path) = fit(&candidate.guides) else {
            continue;
        };
        match space.blocker(&path.points) {
            Ok(Some(hit)) => candidate.branch(&req, hit, &mut queue),
            Ok(None) if path.warnings.is_empty() => return Ok((path, candidate.guides)),
            Ok(None) if fallback.is_none() => fallback = Some((path, candidate.guides)),
            Ok(None) => (),
            Err(_) if fallback.is_some() => break,
            Err(message) => return Err(message),
        }
    }
    fallback.ok_or_else(|| {
        "automatic routing found no clear path. Move the connectors, change wire order or supply via_mm guides.".into()
    })
}
