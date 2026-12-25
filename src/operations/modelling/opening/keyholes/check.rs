//! Check actual native and decoded walls along both legs of the mounting path.
use super::{json, projection, Fit, Mesh, Result, Screw, Value, V};

pub(super) struct Path {
    pub axes: [usize; 3],
    pub entry: V,
    pub seat: V,
    pub fit: Fit,
    pub overlap: f64,
}

// Contiguous panel material to the left and right of the neck at the seat.
// Intersect the horizontal centreline with all projected triangles. Stop
// at the first break, including any pre-existing opening under the head.
fn lips(panel: &Mesh, seat: V, h: usize, head: f64) -> f64 {
    let mut spans = vec![];
    for tri in panel.indices.as_chunks::<3>().0 {
        let points = tri.map(|i| {
            let p = panel.positions[i as usize].map(f64::from);
            (p[h] - seat[h], p[1] - seat[1])
        });
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        for i in 0..3 {
            let ((x, y), (u, v)) = (points[i], points[(i + 1) % 3]);
            if (y > 0.) != (v > 0.) {
                let at = x - y * (u - x) / (v - y);
                lo = lo.min(at);
                hi = hi.max(at);
            }
        }
        if lo < hi {
            spans.push((lo, hi));
        }
    }
    let side = |sign: f64| {
        let mut runs = spans
            .iter()
            .map(|&(l, r)| if sign > 0. { (l, r) } else { (-r, -l) })
            .filter(|&(l, _)| l > 0.)
            .collect::<Vec<_>>();
        runs.sort_by(|a, b| a.0.total_cmp(&b.0));
        let Some(&(start, mut end)) = runs.first() else {
            return 0.;
        };
        for (l, r) in runs {
            if l > end + 1e-10 {
                break;
            }
            end = end.max(r);
        }
        (end.min(head) - start).max(0.)
    };
    side(1.).min(side(-1.))
}

pub(super) struct Envelope {
    pub head: f64,
    pub shaft: f64,
    shoulder: f64,
    inner: f64,
    top: f64,
}

// Measure about the authored centre, also catching off-centre quantization.
pub(super) fn envelope(s: &Screw, screw: &Mesh) -> Envelope {
    let k = s.k;
    let h = 2 - k;
    let center = s.center(0.);
    let radius = |p: V| (p[h] - center[h]).hypot(p[1] - center[1]);
    let split = (s.head + s.shaft) / 2.;
    let (mut shaft, mut head) = (0_f64, 0_f64);
    let (mut shoulder, mut inner) = (f64::INFINITY, f64::INFINITY);
    let mut top = f64::NEG_INFINITY;
    for tri in screw.indices.as_chunks::<3>().0 {
        let points = tri.map(|i| screw.positions[i as usize].map(f64::from));
        for i in 0..3 {
            let (a, b) = (points[i], points[(i + 1) % 3]);
            let r = radius(a);
            if r > split {
                head = head.max(r);
                top = top.max(s.sign * a[k]);
                shoulder = shoulder.min(s.sign * a[k]);
                if radius(b) > split {
                    let flat = |p: V| [p[h] - center[h], p[1] - center[1]];
                    inner = inner.min(projection::edge_squared(flat(a), flat(b)).sqrt());
                }
            } else {
                shaft = shaft.max(r);
            }
        }
    }
    Envelope {
        head,
        shaft,
        shoulder,
        inner,
        top,
    }
}

impl Path {
    pub fn measure(&self, s: &Screw, moving: &[&Mesh], screw: &Mesh) -> Result<Value> {
        let k = s.k;
        let h = 2 - k;
        let panel = moving[0];
        let gap = self.fit.gap;
        let Envelope {
            head,
            shaft,
            shoulder,
            inner,
            top,
        } = envelope(s, screw);
        let face = panel
            .indices
            .iter()
            .map(|&i| f64::from(panel.positions[i as usize][k]) * s.sign)
            .fold(f64::NEG_INFINITY, f64::max);
        let axial = shoulder - face;
        if !inner.is_finite() || shaft == 0. || axial < gap {
            return Err(format!(
                "invalid screw or insufficient room under head of {:?}",
                s.name
            )
            .into());
        }
        let entry = projection::open_radius(panel, self.entry, self.axes) - head;
        let seat = projection::travel_radius(
            panel,
            self.entry,
            self.seat,
            self.axes,
            [f64::NEG_INFINITY, f64::INFINITY],
        ) - shaft;
        let overlap = lips(panel, self.seat, h, inner);
        if overlap < self.overlap
            || [entry, seat]
                .iter()
                .any(|v| !(gap..=gap + 0.00005).contains(v))
        {
            return Err(format!(
                "keyhole for {:?} outside limits in mm: head {:.5}, shank {:.5}, overlap {:.5}",
                s.name,
                entry * 1000.,
                seat * 1000.,
                overlap * 1000.
            )
            .into());
        }

        // Bound all carried geometry swept past the screw by its projected
        // triangles. Ignore only triangles entirely beyond the head.
        let slab = if s.sign > 0. {
            [f64::NEG_INFINITY, top + gap]
        } else {
            [-top - gap, f64::INFINITY]
        };
        for mesh in &moving[1..] {
            let room = projection::travel_radius(mesh, self.entry, self.seat, self.axes, slab);
            if room < head + gap {
                return Err(format!(
                    "{:?} obstructs the mounting path of {:?}",
                    mesh.name, s.name
                )
                .into());
            }
        }
        Ok(json!({"headGapMm":entry*1000.,"shankGapMm":seat*1000.,
            "underHeadGapMm":axial*1000.,"overlapMm":overlap*1000.}))
    }
}
