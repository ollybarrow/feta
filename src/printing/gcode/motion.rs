//! Track travel, material deposition and sampled layer paths in bed coordinates.
use super::{words::Words, Firmware, Job, Layer, Path, Point, XYZ};

const MAX_LAYERS: usize = 65_536;

impl Path {
    pub(super) fn mark(&mut self) {
        // Startup purge lines drawn before the first explicit layer belong
        // with layer one, even when the purge used a different Z.
        if !self.markers && self.layers.len() == 1 {
            self.layers[0].z = None;
        }
        self.markers = true;
        self.pending = true;
    }

    fn add(&mut self, start: Point, end: Point, role: u8) -> Result<(), String> {
        if self.layers.is_empty() {
            self.layers.push(Layer::default());
        }
        let previous = self.layers.last().unwrap().z;
        if previous.is_some_and(|z| {
            self.pending || (role != 0 && !self.markers && (end[2] - z).abs() > 0.0001)
        }) {
            if self.layers.len() == MAX_LAYERS {
                return Err("G-code exceeds 65536 deposited layers".into());
            }
            self.layers.push(Layer::default());
        }
        self.pending = false;
        let layer = self.layers.last_mut().unwrap();
        if role != 0 {
            layer.z.get_or_insert(end[2]);
        }
        // Alternating travel/extrusion must not erase all extruded lines
        // at stride 2. Retain the first out-of-bed segment on every layer.
        let group = match role {
            0 => 0,
            7 => 2,
            _ => 1,
        };
        if self.stride > 0 && layer.categories[group].is_multiple_of(self.stride) {
            layer.moves.push((start[0], start[1], end[0], end[1], role));
        }
        layer.categories[group] += 1;
        layer.count += 1;
        Ok(())
    }
}

impl Job {
    pub(super) fn linear(&mut self, w: &Words) -> Result<(), String> {
        if w.extra_axes() {
            self.incomplete("Additional G0/G1 words were ignored.");
        }
        if let Some(f) = w.get(b'F') {
            if f <= 0. {
                return Err("feed rate must be positive".into());
            }
            self.feed = f * self.unit;
        }
        let start = self.pos;
        for (i, a) in XYZ.into_iter().enumerate() {
            if let Some(v) = w.get(a) {
                self.pos[i] = v * self.unit
                    + if self.relative {
                        start[i]
                    } else {
                        self.offset[i]
                    };
            }
        }
        let tool = &mut self.tools[self.tool];
        let delta = if let Some(v) = w.get(b'E') {
            // G91 forces relative E on Klipper without changing the saved M82/M83 mode.
            let relative_e =
                self.relative_e || (self.firmware == Firmware::Klipper && self.relative);
            let e = v * self.unit + if relative_e { tool.e } else { 0. };
            let delta = e - tool.e;
            tool.e = e;
            delta
        } else {
            0.
        };
        // Retracting, resetting E and restoring it should not consume filament.
        let material = delta * self.flow;
        let consumed = (material - tool.debt).max(0.);
        tool.debt = (tool.debt - material).max(0.);
        self.filament += consumed;
        self.retracted += (-material).max(0.);
        let end = self.pos;
        let length = (end[0] - start[0])
            .hypot(end[1] - start[1])
            .hypot(end[2] - start[2]);
        let timed = if length > 0. { length } else { delta.abs() };
        if timed > 0. {
            if self.feed * self.speed > 0. {
                self.motion_time += timed * 60. / (self.feed * self.speed);
            } else {
                self.warn("Movement with unknown feed rate is missing from the motion estimate.");
            }
        }
        if length == 0. {
            return Ok(());
        }
        if consumed <= 0. {
            self.travel += length;
            self.travel_moves += 1;
            self.path.add(start, end, 0)?;
            return Ok(());
        }
        let fraction = (consumed / material).min(1.);
        let first = std::array::from_fn(|i| start[i] + (end[i] - start[i]) * (1. - fraction));
        if fraction < 1. {
            self.path.add(start, first, 0)?;
        }
        self.travel += length * (1. - fraction);
        self.extrusion += length * fraction;
        self.extrusion_moves += 1;
        let mut outside = false;
        for i in 0..3 {
            self.low[i] = self.low[i].min(first[i]).min(end[i]);
            self.high[i] = self.high[i].max(first[i]).max(end[i]);
            outside |= first[i].min(end[i]) < -1e-6 || first[i].max(end[i]) > self.bed[i] + 1e-6;
        }
        self.out_of_bed += usize::from(outside);
        self.path
            .add(first, end, if outside { 7 } else { self.role })
    }
}
