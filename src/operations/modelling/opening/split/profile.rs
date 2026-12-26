//! Construct mating half profiles in a frame centred on the panel.
//! The two keys engage by sliding through the extrusion thickness.
use super::{layout::Layout, Joint, Point, Result};
use crate::model::{Contour, ProfileExtrusion};

const SLOPE: f64 = 0.35;

impl Joint {
    fn extra(&self, gap: f64) -> f64 {
        // Offset a sloping line along its normal, then intersect with
        // the root/tip plane, which has itself moved forward by gap.
        gap * (SLOPE.hypot(1.) + SLOPE)
    }

    pub fn half_tip(&self) -> f64 {
        self.depth + self.extra(self.offset)
    }

    pub fn engagement(&self) -> f64 {
        self.depth * SLOPE - self.extra(self.offset)
    }

    fn edge(&self, x: f64, half: f64, key: f64, socket: bool) -> Vec<Point> {
        let gap = if socket { self.offset } else { 0. };
        let root = x + gap;
        let tip = root + self.depth;
        let wide = self.depth + self.extra(gap);
        let neck = wide - SLOPE * self.depth;
        let mut points = vec![[root, -half]];
        for y in [-key, key] {
            points.extend([
                [root, y - neck],
                [tip, y - wide],
                [tip, y + wide],
                [root, y + neck],
            ]);
        }
        points.push([root, half]);
        points
    }

    pub fn sections(&self, plate: &ProfileExtrusion) -> Result<(Layout, Vec<ProfileExtrusion>)> {
        let Contour::Rectangle {
            center,
            size,
            radius,
        } = plate.profile
        else {
            return Err("use rectangular stock with optional rounded corners".into());
        };
        let [u, v, _] = plate.plane.axes();
        let (mut rings, chord) = plate.cut_rings()?;
        let mid = [plate.origin[u] + center[0], plate.origin[v] + center[1]];
        for p in rings.iter_mut().flatten() {
            *p = [p[0] - mid[0], p[1] - mid[1]];
        }
        let outer = rings.remove(0);
        let mut layout = self
            .plan(size, radius, &rings, chord)
            .ok_or("no flat split into 2–16 sections clears the holes, web and bed limits")?;
        let a = layout.along;
        let b = 1 - a;
        let half = size[b] / 2.;
        // A rounded rectangle is monotone across each end. Keep all
        // original arc samples, terminating the straight sides at a joint.
        let end = |positive: bool| {
            let mut points: Vec<_> = outer
                .iter()
                .filter(|p| (p[a] > 0.) == positive)
                .map(|p| [p[a], p[b]])
                .collect();
            points.sort_by(|p, q| p[1].total_cmp(&q[1]));
            points
        };
        let mut panels = Vec::new();
        for i in 0..=layout.cuts.len() {
            let left = if i == 0 {
                end(false)
            } else {
                self.edge(layout.cuts[i - 1], half, layout.key, true)
            };
            let right = match layout.cuts.get(i) {
                Some(&x) => self.edge(x, half, layout.key, false),
                None => end(true),
            };
            let points = right
                .into_iter()
                .chain(left.into_iter().rev())
                .map(|p| [p[a] + center[0], p[b] + center[1]])
                .collect();
            panels.push(ProfileExtrusion {
                profile: Contour::Polygon { points },
                holes: Vec::new(),
                ..plate.clone()
            });
        }
        // No seam passes through a cut, so any one vertex identifies
        // the owner. Keep design circles and slots in their original frame.
        for (ring, hole) in rings.iter().zip(&plate.holes) {
            let i = layout.cuts.partition_point(|&x| x < ring[0][a]);
            panels[i].holes.push(hole.clone());
        }
        for x in &mut layout.cuts {
            *x += mid[a];
        }
        Ok((layout, panels))
    }
}
