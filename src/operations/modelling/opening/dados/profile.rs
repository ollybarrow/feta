use super::{Bounds, Cut, Layout, Result, Shape};
use crate::model::{Contour, Plane, ProfileExtrusion};

// The engine stores positions as f32. Round away from the insert, and
// bound the surplus on *each* wall even if the closest wall fits.
pub(super) fn outward(x: f64, packed: f64, delta: f64) -> std::result::Result<f64, &'static str> {
    let edge = if delta > 0. {
        x.max(packed)
    } else {
        x.min(packed)
    };
    let goal = edge + delta;
    let y = goal as f32;
    let actual = f64::from(if delta > 0. && f64::from(y) < goal {
        y.next_up()
    } else if delta < 0. && f64::from(y) > goal {
        y.next_down()
    } else {
        y
    });
    if (actual - goal).abs() + (x - packed).abs() > 0.00005 {
        return Err("cannot represent clearance within 0.05 mm");
    }
    Ok(actual)
}

impl Layout {
    pub(super) fn fit(
        &self,
        source: usize,
        insert: Bounds,
        packed: Bounds,
        mm: f64,
    ) -> std::result::Result<Cut, &'static str> {
        let (k, w, r) = (self.thickness, self.width, self.run);
        let stock = self.stock;
        if insert.low[r].max(packed.low[r]) >= stock.high[r]
            || insert.high[r].min(packed.high[r]) <= stock.low[r]
        {
            return Err("no overlap along the groove");
        }
        let gap = mm / 1000.;
        let (lo, hi) = (stock.low[k], stock.high[k]);
        let enters_high = |s: Bounds| lo < s.low[k] && s.low[k] < hi && hi < s.high[k];
        let enters_low = |s: Bounds| s.low[k] < lo && lo < s.high[k] && s.high[k] < hi;
        let (high, face, floor) = if enters_high(insert) && enters_high(packed) {
            (true, hi, outward(insert.low[k], packed.low[k], -gap)?)
        } else if enters_low(insert) && enters_low(packed) {
            (false, lo, outward(insert.high[k], packed.high[k], gap)?)
        } else {
            return Err("native and Packed shelf must enter one panel face and stop inside");
        };
        Ok(Cut {
            source,
            high,
            face,
            floor,
            start: outward(insert.low[w], packed.low[w], -gap)?,
            end: outward(insert.high[w], packed.high[w], gap)?,
            remaining: if high { floor - lo } else { hi - floor },
        })
    }

    pub(super) fn profile(&self, minimum: f64) -> Result<Shape> {
        let (k, w, r) = (self.thickness, self.width, self.run);
        let Bounds { low, high } = self.stock;
        let mut cuts: Vec<_> = self.cuts.iter().collect();
        cuts.sort_by(|a, b| a.start.total_cmp(&b.start));
        let mut previous = low[w];
        for cut in &cuts {
            if (cut.start - previous)
                .min(cut.remaining)
                .min(high[w] - cut.end)
                * 1000.
                < minimum
            {
                return Err(
                    "overlapping grooves or stock below minWebMm behind or beside a groove".into(),
                );
            }
            previous = cut.end;
        }
        // Walk one broad face forward, then return along the opposite face.
        let plane = [Plane::Yz, Plane::Xz, Plane::Xy][r];
        let point = |depth, width| {
            if plane.axes()[0] == k {
                [depth, width]
            } else {
                [width, depth]
            }
        };
        let edge = |face, side| {
            let mut points = vec![point(face, low[w])];
            for cut in cuts.iter().filter(|c| c.high == side) {
                points.extend([
                    point(face, cut.start),
                    point(cut.floor, cut.start),
                    point(cut.floor, cut.end),
                    point(face, cut.end),
                ]);
            }
            points.push(point(face, high[w]));
            points
        };
        let mut points = edge(high[k], true);
        points.extend(edge(low[k], false).into_iter().rev());
        let mut origin = [0.; 3];
        origin[r] = low[r];
        Ok(Shape::ProfileExtrusion(ProfileExtrusion {
            plane,
            origin,
            distance: high[r] - low[r],
            tolerance: 0.00001,
            profile: Contour::Polygon { points },
            holes: vec![],
        }))
    }
}
