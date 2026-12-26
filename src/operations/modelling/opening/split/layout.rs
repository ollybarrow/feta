//! Reachable seam positions as closed intervals. A greedy cut at the
//! furthest printable point can leave too little stock at the next hole.
use super::{Joint, Point};

#[derive(Clone, Copy)]
struct Span(f64, f64);

impl Span {
    fn intersect(self, other: Span) -> Option<Span> {
        let (lo, hi) = (self.0.max(other.0), self.1.min(other.1));
        // A forward step followed by the reverse subtraction can round
        // a shared endpoint apart. Coalesce within one picometre.
        (lo <= hi + 1e-12).then_some(Span(lo, hi.max(lo)))
    }
}

fn allowed(mut range: Span, mut blocked: Vec<Span>) -> Vec<Span> {
    blocked.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut free = Vec::new();
    for Span(lo, hi) in blocked {
        if lo > range.1 {
            break;
        }
        if range.0 <= lo {
            free.push(Span(range.0, lo));
        }
        range.0 = range.0.max(hi);
    }
    if range.0 <= range.1 {
        free.push(range);
    }
    free
}

// Expand the previous layer by every possible section width. Merge
// overlapping spans before intersecting them with the legal corridors.
fn advance(previous: &[Span], step: Span, free: &[Span]) -> Vec<Span> {
    let mut spans: Vec<Span> = Vec::new();
    for &Span(a, b) in previous {
        let (lo, hi) = (a + step.0, b + step.1);
        if let Some(last) = spans.last_mut().filter(|s| s.1 >= lo) {
            last.1 = hi;
        } else {
            spans.push(Span(lo, hi));
        }
    }
    spans
        .into_iter()
        .flat_map(|s| free.iter().filter_map(move |&f| s.intersect(f)))
        .collect()
}

pub(super) struct Layout {
    pub along: usize,
    pub key: f64,
    pub cuts: Vec<f64>,
}

impl Joint {
    pub fn plan(
        &self,
        size: Point,
        radius: f64,
        holes: &[Vec<Point>],
        chord: f64,
    ) -> Option<Layout> {
        let mut order = [0, 1];
        if size[1] > size[0] {
            order.reverse();
        }
        order
            .into_iter()
            .flat_map(|along| [(along, false), (along, true)])
            .filter_map(|(along, inset)| {
                let width = size[1 - along];
                // The two sockets must leave stock between them and at both ends.
                let key = width / if inset { 6. } else { 4. };
                if key < self.half_tip() + self.web {
                    return None;
                }
                let capacity = self.capacity(width)?;
                let edge = size[along] / 2.;
                let reach = self.depth + self.offset;
                let min = reach + self.web;
                let max = capacity - self.depth + self.offset;
                let blocked = holes
                    .iter()
                    .map(|ring| {
                        let x = ring.iter().map(|p| p[along]);
                        let pad = self.web + chord;
                        // Try the full joint band first. If edge holes force an
                        // extra plate, pull both keys in and reserve only the
                        // straight seam where the entire cut clears both tips.
                        let y = ring.iter().map(|p| p[1 - along]);
                        let bottom = y.clone().fold(f64::INFINITY, f64::min);
                        let top = y.fold(f64::NEG_INFINITY, f64::max);
                        let clear = [-key, key]
                            .into_iter()
                            .all(|c| (bottom - c).max(c - top) >= self.half_tip() + pad);
                        let extent = if inset && clear { self.offset } else { reach };
                        Span(
                            x.clone().fold(f64::INFINITY, f64::min) - extent - pad,
                            x.fold(f64::NEG_INFINITY, f64::max) + pad,
                        )
                    })
                    .collect();
                let room = edge - radius - self.web;
                let free = allowed(Span(-room, room - reach), blocked);
                // First piece has no socket. Last piece has no projecting tail.
                let start = Span(-edge, -edge + capacity - self.depth);
                let end = Span(edge - capacity - self.offset, edge);
                let first = free
                    .iter()
                    .filter_map(|&f| f.intersect(start))
                    .collect::<Vec<_>>();
                let mut layers = vec![first];
                for count in 1..=15 {
                    let layer = &layers[count - 1];
                    if layer.is_empty() {
                        break;
                    }
                    if layer.iter().any(|&s| s.intersect(end).is_some()) {
                        // Choose near-equal lengths where possible, working backwards
                        // through positions known to have a feasible predecessor.
                        let mut cuts = Vec::new();
                        let mut window = end;
                        for (i, spans) in layers.iter().enumerate().rev() {
                            let ideal = size[along] * (i + 1) as f64 / (count + 1) as f64
                                - edge
                                - reach / 2.;
                            let x = spans
                                .iter()
                                .filter_map(|s| s.intersect(window))
                                .map(|s| ideal.clamp(s.0, s.1))
                                .min_by(|a, b| (a - ideal).abs().total_cmp(&(b - ideal).abs()))?;
                            cuts.push(x);
                            window = Span(x - max, x - min);
                        }
                        cuts.reverse();
                        return Some(Layout { along, key, cuts });
                    }
                    if max < min {
                        break;
                    }
                    layers.push(advance(layer, Span(min, max), &free));
                }
                None
            })
            .min_by_key(|p| p.cuts.len())
    }
}
