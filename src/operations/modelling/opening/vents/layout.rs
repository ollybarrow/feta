//! Search centred banks on both panel axes, with a centre row or a
//! centre web. Split long runs evenly to leave intermediate ribs.
use super::{strips::Field, Point, Result};
use crate::model::{Contour, ProfileExtrusion};
use std::f64::consts::TAU;

pub(super) struct Fit {
    pub width: f64,
    pub web: f64,
    pub length: f64,
    pub target: f64,
}

struct Slot {
    center: Point,
    length: f64,
}

struct Pattern {
    vertical: bool,
    slots: Vec<Slot>,
    area: f64,
}

impl Fit {
    fn split(&self, [start, end]: Point, y: f64, pad: f64, slots: &mut Vec<Slot>) {
        let span = end - start + pad;
        let max = (span / (2. * self.width + pad)).floor() as usize;
        let count = ((span / (self.length + pad)).ceil() as usize)
            .min(max)
            .min(128);
        if count == 0 {
            return;
        }
        let step = span / count as f64;
        for i in 0..count {
            slots.push(Slot {
                center: [start + step * (i as f64 + 0.5) - pad / 2., y],
                length: (step - pad).min(self.length),
            });
        }
    }

    pub fn plan(&self, spec: &ProfileExtrusion, mut field: Field) -> Result<Vec<Contour>> {
        // A sampled pair of semicircles loses area to chord error. Use
        // the panel's own tessellator to budget vertices and this loss.
        let radius = self.width / 2.;
        let probe = ProfileExtrusion {
            origin: [0.; 3],
            plane: spec.plane,
            distance: self.width,
            tolerance: spec.tolerance,
            profile: Contour::Circle {
                center: [0.; 2],
                radius,
            },
            holes: vec![],
        };
        let n = probe.rings()?[0].len();
        let cap = n as f64 * radius * radius * (TAU / n as f64).sin() / 2.;
        let limit = 128
            .min(256 - spec.holes.len())
            .min((8192 - field.edges.len()) / (n + 2));
        let pad = self.web + 2. * spec.tolerance + 0.000002;
        let pitch = self.width + pad;
        let mut best: Option<Pattern> = None;
        let mut available = 0_f64;
        for vertical in [false, true] {
            if vertical {
                field.transpose();
            }
            let ys = field.edges.iter().map(|e| e[0][1]);
            let low = ys.clone().fold(f64::INFINITY, f64::min);
            let high = ys.fold(f64::NEG_INFINITY, f64::max);
            let mid = (low + high) / 2.;
            for offset in [0., 0.5] {
                let mut slots = vec![];
                let mut area = 0.;
                for row in 0..128 {
                    let dy = (row as f64 + offset) * pitch;
                    if dy + radius + pad > (high - low) / 2. {
                        break;
                    }
                    let before = slots.len();
                    for sign in [1., -1.] {
                        if dy == 0. && sign < 0. {
                            continue;
                        }
                        let y = mid + sign * dy;
                        for span in field.row(y, self.width, pad) {
                            self.split(span, y, pad, &mut slots);
                            if slots.len() > limit {
                                break;
                            }
                        }
                    }
                    if slots.len() > limit {
                        break;
                    }
                    for s in &slots[before..] {
                        area += (s.length - self.width) * self.width + cap;
                    }
                    available = available.max(area);
                    if area < self.target {
                        continue;
                    }
                    if best
                        .as_ref()
                        .is_none_or(|p| (slots.len(), area) < (p.slots.len(), p.area))
                    {
                        best = Some(Pattern {
                            vertical,
                            slots,
                            area,
                        });
                    }
                    break;
                }
            }
        }
        let Some(pattern) = best else {
            return Err(format!("vent layout needs {:.3} mm², centred search found up to {:.3} mm² within {limit} slots. Reduce the target, width or web or increase maxSlotLengthMm",self.target*1e6,available*1e6).into());
        };
        // Shorten each slot around its centre, without moving a rib or
        // reducing end clearance. Leave a small allowance for f32 export.
        let min_area = pattern.slots.len() as f64 * (self.width * self.width + cap);
        let scale = if pattern.area <= min_area {
            1.
        } else {
            ((self.target * 1.0005 - min_area) / (pattern.area - min_area)).clamp(0., 1.)
        };
        let [u, v, _] = spec.plane.axes();
        Ok(pattern
            .slots
            .into_iter()
            .map(|slot| {
                let mut p = slot.center;
                if pattern.vertical {
                    p.swap(0, 1);
                }
                let minimum = 2. * self.width;
                Contour::Slot {
                    center: [p[0] - spec.origin[u], p[1] - spec.origin[v]],
                    length: minimum + (slot.length - minimum) * scale,
                    width: self.width,
                    angle_deg: if pattern.vertical { 90. } else { 0. },
                }
            })
            .collect())
    }
}
