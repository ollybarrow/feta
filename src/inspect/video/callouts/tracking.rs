//! One byte per screen pixel joins label placement to the same surface as the part ID pass.
use super::{draw, plan::Label, Image, Overlay, Plan};
use serde_json::json;

#[derive(Default)]
struct Stats {
    count: u64,
    sx: u64,
    sy: u64,
    target: Option<[usize; 2]>,
    choices: Vec<Option<Pin>>,
}

#[derive(Clone, Copy)]
struct Pin {
    xy: [usize; 2],
    score: f64,
}

impl Stats {
    fn best_pin(&self, cards: usize) -> Option<[usize; 2]> {
        self.choices
            .iter()
            .enumerate()
            .filter(|(blocked, _)| cards & blocked == 0)
            .filter_map(|(_, pin)| *pin)
            .min_by(|a, b| a.score.total_cmp(&b.score))
            .map(|p| p.xy)
    }
}

// Only six slots can be active. Choose the largest compatible subset, with
// earlier cues winning ties. A suppressed card never hides another pin.
fn layout(stats: &mut [Stats]) {
    let cards = (1usize..(1 << stats.len()))
        .filter(|&cards| {
            stats
                .iter()
                .enumerate()
                .all(|(i, s)| cards & (1 << i) == 0 || s.best_pin(cards).is_some())
        })
        .max_by_key(|cards| (cards.count_ones(), cards.reverse_bits()))
        .unwrap_or(0);
    for (i, info) in stats.iter_mut().enumerate() {
        if cards & (1 << i) != 0 {
            info.target = info.best_pin(cards);
        }
    }
}

pub(in crate::inspect::video) struct Tracker<'a> {
    plan: &'a Plan,
    frame: usize,
    size: [usize; 2],
    labels: Vec<&'a Label>,
    slots: Vec<u8>,
    hits: Vec<u8>,
}

impl<'a> Tracker<'a> {
    pub(super) fn new(plan: &'a Plan, frame: usize, size: [usize; 2], parts: usize) -> Self {
        let labels: Vec<_> = plan
            .labels
            .iter()
            .filter(|l| (l.cue.start..l.cue.end).contains(&frame))
            .collect();
        let mut slots = vec![0; parts];
        for (i, label) in labels.iter().enumerate() {
            slots[label.part] = i as u8 + 1;
        }
        let hits = if labels.is_empty() {
            Vec::new()
        } else {
            vec![0; size[0] * size[1]]
        };
        Self {
            plan,
            frame,
            size,
            labels,
            slots,
            hits,
        }
    }

    pub(super) fn active(&self) -> bool {
        !self.labels.is_empty()
    }

    pub(in crate::inspect::video) fn mark(&mut self, pixel: usize, part: usize) {
        let slot = self.slots[part];
        if slot != 0 {
            self.hits[pixel] = slot;
        }
    }

    // A silhouette centroid can fall inside a hole or on another mesh. Search
    // real surface samples, biasing ties toward the authored side of the frame.
    fn targets(&self) -> Vec<Stats> {
        let [w, h] = self.size;
        let mut stats: Vec<_> = self
            .labels
            .iter()
            .map(|_| Stats {
                choices: vec![None; 1 << self.labels.len()],
                ..Stats::default()
            })
            .collect();
        let points = self
            .hits
            .iter()
            .enumerate()
            .filter(|(_, slot)| **slot != 0)
            .map(|(i, &s)| (s as usize - 1, i % w, i / w));
        for (s, x, y) in points.clone() {
            let info = &mut stats[s];
            info.sx += x as u64;
            info.sy += y as u64;
            info.count += 1;
        }
        let clearance = (w.min(h) / 60).max(6);
        for (s, x, y) in points {
            let mut blocked = 0;
            for (j, label) in self.labels.iter().enumerate() {
                let [a, b, c, d] = label.card.rect;
                if x + clearance >= a
                    && x < a + c + clearance
                    && y + clearance >= b
                    && y < b + d + clearance
                {
                    blocked |= 1 << j;
                }
            }
            if blocked & (1 << s) != 0 {
                continue;
            }
            let info = &mut stats[s];
            let [a, b, c, d] = self.labels[s].card.rect;
            let dx = x as f64 - info.sx as f64 / info.count as f64;
            let dy = y as f64 - info.sy as f64 / info.count as f64;
            let leader = (x.abs_diff(a + c / 2).pow(2) + y.abs_diff(b + d / 2).pow(2)) as f64;
            let score = dx * dx + dy * dy + 0.018 * leader;
            let choice = &mut info.choices[blocked];
            if choice.is_none_or(|pin| score < pin.score) {
                *choice = Some(Pin { xy: [x, y], score });
            }
        }
        layout(&mut stats);
        stats
    }

    pub(in crate::inspect::video) fn finish(self) -> Overlay {
        let stats = self.targets();
        let mut image = Image::new(self.size[0], self.size[1], [0; 4]);
        let mut report = Vec::new();
        for (label, info) in self.labels.iter().zip(&stats) {
            let cue = &label.cue;
            let opacity = cue.opacity(self.frame);
            let status = if let Some(point) = info.target {
                draw::leader(&mut image, label, point, self.plan.accent, opacity);
                "visible"
            } else if info.count == 0 {
                "hidden"
            } else {
                "covered"
            };
            report.push(
                json!({"part":cue.part,"text":cue.text,"detail":cue.detail,"slot":cue.slot,
                "status":status,"target":info.target,"box":label.card.rect,
                "opacity":if info.target.is_some(){opacity}else{0.},"pixels":info.count}),
            );
        }
        for (label, info) in self.labels.iter().zip(&stats) {
            if info.target.is_some() {
                draw::card(self.plan, &mut image, label, label.cue.opacity(self.frame));
            }
        }
        Overlay {
            image,
            report: report.into(),
        }
    }
}
