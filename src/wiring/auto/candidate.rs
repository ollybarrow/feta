//! Rank detours and generate new guides around the first obstruction.
use super::{box_gap2, length, segment_gap2, Block, Request};
use crate::model::math::{add, scale, sub, V};

const MAX_GUIDES: usize = 18;

pub(super) struct Candidate {
    pub(super) guides: Vec<V>,
    pub(super) cost: f64,
}

impl Candidate {
    fn new(guides: Vec<V>, req: &Request<'_>) -> Self {
        // Penalise additional corners to prefer long simple runs.
        let mut cost = req.bend * 0.3 * guides.len() as f64;
        let mut previous = req.start;
        for &p in &guides {
            cost += length(sub(p, previous));
            previous = p;
        }
        cost += length(sub(req.end, previous));
        Self { guides, cost }
    }

    pub(super) fn branch(&self, req: &Request<'_>, hit: (Block, [V; 2]), queue: &mut Vec<Self>) {
        if self.guides.len() >= MAX_GUIDES {
            return;
        }
        let (block, [u, v]) = hit;
        // A straight section can span several collinear guides after the
        // route builder drops redundant controls. Locate the affected leg
        // by its distance to the obstacle and to the colliding section.
        let leg = self
            .guides
            .windows(2)
            .enumerate()
            .min_by(|(_, a), (_, b)| {
                let score =
                    |p: &[V]| box_gap2(p[0], p[1], block.bounds) + segment_gap2(p[0], p[1], u, v);
                score(a).total_cmp(&score(b))
            })
            .unwrap()
            .0;
        let a = self.guides[leg];
        let b = self.guides[leg + 1];
        let d = sub(b, a);
        let along = (0..3)
            .max_by(|&i, &j| d[i].abs().total_cmp(&d[j].abs()))
            .unwrap();
        if d[along].abs() < 1e-7 {
            return;
        }

        // Place two guides beyond either face in each transverse axis.
        // The extra setback leaves room for a fillet before the obstruction.
        for extra in [req.bend * 0.35, req.bend * 2.] {
            let margin = block.gap + extra;
            let low = (block.bounds.low[along] - margin - a[along]) / d[along];
            let high = (block.bounds.high[along] + margin - a[along]) / d[along];
            let near = low.min(high).clamp(0., 1.);
            let far = low.max(high).clamp(0., 1.);
            if far <= near {
                continue;
            }
            for side in (0..3).filter(|&axis| axis != along) {
                for off in [
                    block.bounds.high[side] + margin,
                    block.bounds.low[side] - margin,
                ] {
                    let shifted = |t| {
                        let mut p = add(a, scale(d, t));
                        p[side] = off;
                        p
                    };
                    let pair = [shifted(near), shifted(far)];
                    if length(sub(a, pair[0])) < 1e-6 || length(sub(b, pair[1])) < 1e-6 {
                        continue;
                    }
                    let mut next = self.guides.clone();
                    next.splice(leg + 1..leg + 1, pair);
                    queue.push(Self::new(next, req));
                }
            }
        }
    }
}

pub(super) fn seeds(req: &Request<'_>, direct_failed: bool) -> Vec<Candidate> {
    // Explicit exit handles make the resulting guides replayable with
    // manual routing. Shorter handles allow detours in confined spaces.
    let mut queue = vec![];
    for span in [req.lead + req.bend, req.lead] {
        let a = add(req.start, scale(req.start_exit, span));
        let b = add(req.end, scale(req.end_exit, span));
        queue.push(Candidate::new(vec![a, b], req));
        if direct_failed {
            // When an exit points away from its destination a straight
            // attempt can fold back before producing a path to check.
            // Seed a return bend on either side of each world axis.
            for axis in 0..3 {
                for sign in [-1., 1.] {
                    let mut shift = [0.; 3];
                    shift[axis] = sign * (2.5 * req.bend + req.clearance);
                    queue.push(Candidate::new(
                        vec![a, add(a, shift), add(b, shift), b],
                        req,
                    ));
                }
            }
        }
    }
    queue
}
