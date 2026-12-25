//! Maximal free rectangles in the bed plane. Fit the actual footprints, then
//! reserve a gap around each one, so no extra gap is required at the edge.
use super::{Pose, Settings, V};

#[derive(Clone, Copy)]
struct Rect {
    x: f64,
    y: f64,
    right: f64,
    back: f64,
}

impl Rect {
    fn contains(self, other: Self) -> bool {
        self.x <= other.x
            && self.y <= other.y
            && self.right >= other.right
            && self.back >= other.back
    }

    fn insert(self, free: &mut Vec<Rect>) {
        if self.x >= self.right || self.y >= self.back || free.iter().any(|r| r.contains(self)) {
            return;
        }
        free.retain(|r| !self.contains(*r));
        free.push(self);
    }
}

fn cut(free: &mut Vec<Rect>, occupied: Rect) {
    let mut split = vec![];
    // The free rectangles may overlap. Trim every one the new item hits.
    free.retain(|&r| {
        if r.x >= occupied.right
            || r.right <= occupied.x
            || r.y >= occupied.back
            || r.back <= occupied.y
        {
            return true;
        }
        split.extend([
            Rect {
                right: occupied.x,
                ..r
            },
            Rect {
                x: occupied.right,
                ..r
            },
            Rect {
                back: occupied.y,
                ..r
            },
            Rect {
                y: occupied.back,
                ..r
            },
        ]);
        false
    });
    for r in split {
        r.insert(free);
    }
}

#[derive(Clone, Copy)]
pub(super) enum Mode {
    Longest,
    Preferred,
    Rotate,
    Compact,
}

impl Mode {
    fn rank(self, p: Pose) -> [f64; 3] {
        match self {
            Self::Preferred | Self::Longest | Self::Rotate => [p.overhang, -p.contact, p.size[2]],
            Self::Compact => [p.size[0] * p.size[1], p.overhang, -p.contact],
        }
    }
}

// A partial attempt fills one bed and leaves the skipped indices for the next.
pub(super) fn attempt(
    groups: &[Vec<Pose>],
    opts: &Settings,
    tol: f64,
    mode: Mode,
    partial: bool,
) -> Option<Vec<(usize, Pose, V)>> {
    let [width, depth, _] = opts.bed_mm;
    let mut free = vec![Rect {
        x: opts.margin_mm,
        y: opts.margin_mm,
        right: width - opts.margin_mm,
        back: depth - opts.margin_mm,
    }];
    let mut order: Vec<_> = (0..groups.len() * opts.copies).collect();
    order.sort_by(|&a, &b| {
        let extent = |i: usize| {
            let [w, d, _] = groups[i % groups.len()][0].size;
            if matches!(mode, Mode::Rotate) {
                w * d
            } else {
                w.max(d)
            }
        };
        extent(b).total_cmp(&extent(a))
    });
    let mut placements = Vec::new();
    let mut right = 0f64;
    let mut back = 0f64;
    for i in order {
        let choices = &groups[i % groups.len()];
        let mut best = None;
        let mut score = [f64::INFINITY; 7];
        for &p in choices {
            let [a, b, c] = mode.rank(p);
            for r in &free {
                let dx = r.right - r.x - p.size[0];
                let dy = r.back - r.y - p.size[1];
                if dx < -tol || dy < -tol {
                    continue;
                }
                let rank = [a, b, c, dx.min(dy), dx.max(dy), r.y, r.x];
                if rank < score {
                    score = rank;
                    best = Some((p, r.x, r.y));
                }
            }
            if matches!(mode, Mode::Preferred) {
                break;
            }
        }
        let Some((pose, x, y)) = best else {
            if partial {
                continue;
            }
            return None;
        };
        right = right.max(x + pose.size[0]);
        back = back.max(y + pose.size[1]);
        placements.push((i, pose, [x, y, 0.]));
        cut(
            &mut free,
            Rect {
                x: x - opts.gap_mm,
                y: y - opts.gap_mm,
                right: x + pose.size[0] + opts.gap_mm,
                back: y + pose.size[1] + opts.gap_mm,
            },
        );
    }
    placements.sort_unstable_by_key(|(i, _, _)| *i);
    // All items initially touch the lower-left corner of a free rectangle.
    // Centre their combined extent, leaving copies in original scene order.
    let shift_x = (width - opts.margin_mm - right) * 0.5;
    let shift_y = (depth - opts.margin_mm - back) * 0.5;
    Some(
        placements
            .into_iter()
            .map(|(i, p, [x, y, _])| (i, p, [x + shift_x, y + shift_y, 0.]))
            .collect(),
    )
}

pub(super) fn place(
    groups: &[Vec<Pose>],
    opts: &Settings,
    tol: f64,
) -> Result<Vec<(Pose, V)>, String> {
    for mode in [Mode::Preferred, Mode::Rotate, Mode::Compact] {
        if let Some(layout) = attempt(groups, opts, tol, mode, false) {
            return Ok(layout.into_iter().map(|(_, pose, at)| (pose, at)).collect());
        }
    }
    Err("could not fit all print groups with the requested gap and margin. Try fewer copies, a smaller scale or a larger bed".into())
}
