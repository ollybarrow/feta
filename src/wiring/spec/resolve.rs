//! Resolve mounted connector frames and insulated wire diameters.
use super::{label, point, range, Connector, Mount, Pins, Wire, KINDS};
use crate::{
    model::{
        self,
        math::{add, cross, unit, V},
    },
    session::Session,
};
use serde_json::json;
use std::collections::HashSet;

impl Mount {
    pub fn resolve(&self, base: &Session) -> Result<Connector, String> {
        let Some(&(_, pitch, default_color)) = KINDS.iter().find(|k| k.0 == self.kind) else {
            return Err(format!(
                "unknown connector kind {:?}, see feta wiring catalog",
                self.kind
            ));
        };
        if self.name.contains('.') {
            return Err("connector names cannot contain a dot".into());
        }
        let pins = match &self.pins {
            Pins::Names(labels) if (1..=32).contains(&labels.len()) => labels.clone(),
            Pins::Count(count) if (1..=32).contains(count) => {
                (1..=*count).map(|i| i.to_string()).collect()
            }
            _ => return Err("pins must be a count or a list of 1..32 names".into()),
        };
        let rows = self.rows.unwrap_or(1);
        if !matches!(rows, 1 | 2) || !pins.len().is_multiple_of(rows) {
            return Err("use one or two equally populated pin rows".into());
        }
        let mut seen = HashSet::new();
        for pin in &pins {
            label(pin, 32, "pin")?;
            if pin.contains('.') || !seen.insert(pin) {
                return Err(format!(
                    "connector {:?} needs distinct pin names without dots",
                    self.name
                ));
            }
        }
        for (pin, net) in &self.pin_nets {
            if !seen.contains(pin) {
                return Err(format!("unknown pin {}.{pin}", self.name));
            }
            label(net, 96, "net")?;
        }
        let color = self.color.as_deref().unwrap_or(default_color);
        model::parse_color(Some(color))?;
        let exit = unit(self.exit).ok_or("connector exit must be a nonzero direction")?;
        let hint = self.up.unwrap_or(if exit[1].abs() > 0.999 {
            [0., 0., 1.]
        } else {
            [0., 1., 0.]
        });
        let right = unit(cross(hint, exit)).ok_or("up cannot be parallel to exit")?;
        let up = unit(cross(exit, right)).ok_or("invalid connector frame")?;
        let mut at_mm = self.at_mm;
        if let Some(part) = &self.part {
            let stats = base.inspect(Some(part))?;
            let [min, max]: [V; 2] =
                serde_json::from_value(json!([stats["mesh"]["min"], stats["mesh"]["max"]]))
                    .map_err(|e| e.to_string())?;
            at_mm = add(at_mm, add(min, max).map(|x| x * 500.));
        }
        point(at_mm)?;
        Ok(Connector {
            name: self.name.clone(),
            kind: self.kind.clone(),
            at_mm,
            exit,
            up,
            pins,
            rows,
            color: Some(color.to_owned()),
            part: self.part.clone(),
            pitch_mm: range(self.pitch_mm.unwrap_or(pitch), 0.5, 100., "pitch_mm")?,
        })
    }
}

impl Wire {
    pub fn diameter(&self) -> Result<f64, String> {
        if self.awg.is_some_and(|g| g > 40) {
            return Err("awg must be between 0 and 40".into());
        }
        // AWG is bare conductor size. Insulated OD should come from the cable data sheet.
        let bare = self
            .awg
            .map(|g| 0.127 * 92_f64.powf((36. - f64::from(g)) / 39.));
        let diameter = range(
            self.diameter_mm
                .unwrap_or_else(|| bare.map_or(1.6, |d| d + 0.8)),
            0.05,
            100.,
            "diameter_mm",
        )?;
        if bare.is_some_and(|d| diameter < d) {
            return Err("diameter_mm is smaller than the nominal bare AWG conductor".into());
        }
        Ok(diameter)
    }
}
