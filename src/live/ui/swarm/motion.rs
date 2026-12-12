//! Deterministic choreography. Keep every part in its own owner's track and
//! use a shared rigid translation for each packet of fasteners or trim.
mod order;
use super::super::groups::{groups, Group};
use feta::inspect::LivePart;
use std::collections::{BTreeMap, HashMap};

type Point = [f32; 3];
const PLACED: [f32; 4] = [0., 0., 0., 1.];

struct Step {
    group: Group,
    track: usize,
    previous: Option<Point>,
    start: f32,
    duration: f32,
    shift: Point,
}

pub(in crate::live::ui) struct Plan {
    steps: Vec<Step>,
    pub owners: Vec<usize>,
}

pub(in crate::live::ui) struct Sample {
    pub poses: Vec<[f32; 4]>,
    pub(super) pointers: Vec<Pointer>,
    pub installed: usize,
}

pub(super) struct Pointer {
    pub track: usize,
    pub owner: Option<usize>,
    pub from: Option<Point>,
    pub anchor: Point,
    pub extent: Point,
    pub phase: f32,
}

pub(super) fn ease(t: f32) -> f32 {
    let k = t.clamp(0., 1.);
    k * k * (3. - 2. * k)
}

impl Plan {
    pub fn new(nodes: &[LivePart], owners: HashMap<String, usize>) -> Self {
        let mut jobs = BTreeMap::<_, Vec<_>>::new();
        let mut lo = [f32::INFINITY; 3];
        let mut hi = [f32::NEG_INFINITY; 3];
        for g in groups(nodes, &owners) {
            for k in 0..3 {
                lo[k] = lo[k].min(g.center[k] - g.extent[k] * 0.5);
                hi[k] = hi[k].max(g.center[k] + g.extent[k] * 0.5);
            }
            jobs.entry(g.owner).or_default().push(g);
        }
        let span = (0..3).map(|k| hi[k] - lo[k]).fold(0., f32::max);
        let mut steps = vec![];
        let mut first = 0;
        let assigned = jobs.keys().filter_map(|&i| i).collect::<Vec<_>>();
        let solo = assigned.is_empty();
        for (owner, mut job) in jobs {
            order::arrange(&mut job, nodes);
            let trim = owner.is_none() && !solo;
            let width = (job.len() as f32 / 8.)
                .ceil()
                .clamp(1., if solo { 12. } else { 4. }) as usize;
            let mut last = vec![None; width];
            let count = job.len();
            for (i, group) in job.into_iter().enumerate() {
                let lane = i % width;
                let track = first + lane;
                let n = (count - lane).div_ceil(width);
                let stagger = (track as f32 * 0.618_034).fract();
                let begin = if trim { 0.65 } else { 0.006 + 0.068 * stagger };
                let end = 0.886 - 0.063 * (track as f32 * 0.383).fract();
                let duration = ((end - begin) / n as f32).min(0.24);
                let start = begin + duration * (i / width) as f32;
                let mut shift = [0.; 3];
                // Come in along the assembly's dominant radial direction.
                let axis = (0..3)
                    .max_by(|&a, &b| {
                        let distance = |k: usize| (group.center[k] - (lo[k] + hi[k]) * 0.5).abs();
                        distance(a).total_cmp(&distance(b))
                    })
                    .unwrap();
                let sign = (group.center[axis] - (lo[axis] + hi[axis]) * 0.5).signum();
                shift[axis] = if axis == 1 { 1. } else { sign } * span * (0.07 + 0.075 * stagger);
                shift[1] += 0.035 * span;
                let previous = last[lane].replace(group.center);
                steps.push(Step {
                    group,
                    track,
                    previous,
                    start,
                    duration,
                    shift,
                });
            }
            first += width;
        }
        Self {
            steps,
            owners: assigned,
        }
    }

    pub fn sample(&self, nodes: &[LivePart], t: f32) -> Sample {
        let mut poses = vec![[0.; 4]; nodes.len()];
        let mut pointers = vec![];
        let mut installed = 0;
        for step in &self.steps {
            let phase = (t - step.start) / step.duration;
            if phase < 0. {
                continue;
            }
            let g = &step.group;
            let k = ease((phase - 0.28) / 0.56);
            let scale = ease((phase - 0.28) / 0.24);
            let shift = step.shift.map(|v| v * (1. - k));
            if phase >= 0.84 {
                for &i in &g.indices {
                    poses[i] = PLACED;
                }
                installed += g.indices.len();
            } else if scale > 0. {
                for &i in &g.indices {
                    // Scale about the packet center, not each fastener's origin.
                    let mut pose = [0., 0., 0., scale];
                    for j in 0..3 {
                        pose[j] = shift[j] + (g.center[j] - nodes[i].center[j]) * (1. - scale);
                    }
                    poses[i] = pose;
                }
            }
            if phase < 1. {
                pointers.push(Pointer {
                    track: step.track,
                    owner: g.owner,
                    from: step.previous,
                    phase,
                    anchor: std::array::from_fn(|j| g.center[j] + shift[j]),
                    extent: g.extent,
                });
            }
        }
        Sample {
            poses,
            pointers,
            installed,
        }
    }
}

#[cfg(test)]
mod tests;
