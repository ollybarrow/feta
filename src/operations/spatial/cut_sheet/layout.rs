//! MaxRects with a short-side fit score. Each occupied rectangle reserves
//! the gap above and to the right. Extend the bin there by the same amount.
use super::{Panel, Point, Stock};

#[derive(Clone, Copy)]
pub(super) struct Placement {
    pub origin: Point,
    pub size: Point,
    pub rotated: bool,
}

#[derive(Clone, Copy, PartialEq)]
struct Rect {
    lo: Point,
    hi: Point,
}

// Use a very small allowance only for arithmetic on millimetre coordinates.
const EPS: f64 = 1e-8;

impl Rect {
    fn contains(self, r: Self) -> bool {
        (0..2).all(|k| r.lo[k] >= self.lo[k] && r.hi[k] <= self.hi[k])
    }

    fn split(self, used: Self, next: &mut Vec<Self>) {
        if (0..2).any(|k| used.lo[k] >= self.hi[k] || self.lo[k] >= used.hi[k]) {
            next.push(self);
            return;
        }
        for k in 0..2 {
            if used.lo[k] > self.lo[k] {
                let mut r = self;
                r.hi[k] = used.lo[k];
                next.push(r);
            }
            if used.hi[k] < self.hi[k] {
                let mut r = self;
                r.lo[k] = used.hi[k];
                next.push(r);
            }
        }
    }
}

fn place(order: &[usize], panels: &[Panel], stock: Stock) -> Option<Vec<Placement>> {
    let mut free = vec![Rect {
        lo: [stock.margin; 2],
        hi: stock.size.map(|d| d - stock.margin + stock.gap),
    }];
    let mut result = vec![None; order.len()];
    for &i in order {
        let [w, h] = panels[i].size;
        let mut best = (f64::INFINITY, f64::INFINITY);
        let mut chosen = None;
        for r in &free {
            for (size, rotated) in [([w, h], false), ([h, w], true)] {
                if rotated && !stock.rotate {
                    continue;
                }
                let hi = std::array::from_fn(|k| r.lo[k] + size[k] + stock.gap);
                let [x, y] = [r.hi[0] - hi[0], r.hi[1] - hi[1]];
                let score = (x.min(y), x.max(y));
                if score.0 >= -EPS && score < best {
                    best = score;
                    chosen = Some(Rect { lo: r.lo, hi });
                    result[i] = Some(Placement {
                        origin: r.lo,
                        size,
                        rotated,
                    });
                }
            }
        }
        let used = chosen?;
        let mut next = Vec::new();
        for r in free.drain(..) {
            r.split(used, &mut next);
        }
        // Maximal free rectangles may overlap. Prune contained rectangles,
        // keeping the first of any duplicates for repeatable tie breaking.
        for (j, &r) in next.iter().enumerate() {
            if !next
                .iter()
                .enumerate()
                .any(|(k, &other)| (k < j || other != r) && other.contains(r))
            {
                free.push(r);
            }
        }
    }
    result.into_iter().collect()
}

fn valid(items: &[Placement], stock: Stock) -> bool {
    items.iter().enumerate().all(|(i, a)| {
        let inside = (0..2).all(|k| {
            a.origin[k] >= stock.margin
                && a.origin[k] + a.size[k] <= stock.size[k] - stock.margin + EPS
        });
        inside
            && items[..i].iter().all(|b| {
                (0..2).any(|k| {
                    a.origin[k] + a.size[k] + stock.gap <= b.origin[k] + EPS
                        || b.origin[k] + b.size[k] + stock.gap <= a.origin[k] + EPS
                })
            })
    })
}

pub(super) fn layout(panels: &[Panel], stock: Stock) -> Result<Vec<Placement>, String> {
    let mut order: Vec<_> = (0..panels.len()).collect();
    for area in [true, false] {
        let score = |i: &usize| {
            let [w, h] = panels[*i].size;
            if area {
                w * h
            } else {
                w.max(h)
            }
        };
        order.sort_by(|i, j| score(j).total_cmp(&score(i)));
        for rotate in [false, true] {
            if rotate && !stock.rotate {
                continue;
            }
            if let Some(items) = place(&order, panels, Stock { rotate, ..stock }) {
                if valid(&items, stock) {
                    return Ok(items);
                }
            }
        }
    }
    Err("no single-sheet layout found with these margins, gaps and rotation constraints".into())
}
