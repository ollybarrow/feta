//! Refit one board without discarding custom cuts or filling an occupied slot.
use super::{index, Bounds, Edit, Grid, Layout, Result, Shape};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Shift {
    part: String,
    by_mm: f64,
}

impl Grid {
    pub(super) fn shift(&self, edit: &mut Edit, request: Shift) -> Result<Vec<Layout>> {
        let i = index(&edit.scene, &request.part)?;
        let layouts = self.layouts(&edit.bounds)?;
        let moved = layouts
            .iter()
            .find(|l| l.target == i)
            .ok_or("move must target a grid member")?;
        // Reconstruct the previous cut list first. Never replace an
        // unrelated outline, a drilled hole or a partially selected grid.
        for l in &layouts {
            let shape = &edit.scene.parts[l.target].shape;
            if l.slotted(shape, self.web)? != *shape {
                return Err(
                    "move requires the complete unmodified grid and original clearance".into(),
                );
            }
        }
        let axis = moved.run;
        let offset = request.by_mm / 1000.;
        let Shape::ProfileExtrusion(board) = &mut edit.scene.parts[i].shape else {
            return Err("move requires a fitted board".into());
        };
        board.origin[axis] += offset;
        let base = board.origin[axis];
        let mut next = moved.stock;
        for (end, value) in [
            (&mut next.low[axis], base),
            (&mut next.high[axis], base + board.distance),
        ] {
            let shifted = f64::from(value as f32);
            if shifted == *end || (shifted - *end - offset).abs() > 0.000005 {
                return Err("move must change the position within 0.005 mm".into());
            }
            *end = shifted;
        }

        self.clear(edit, next)?;
        edit.bounds[i] = next;
        let revised = self.layouts(&edit.bounds)?;
        // A shorter divider can leave a pocket exposed in front. Moving
        // the divider also adds material to that pocket in every shelf.
        for (old, new) in layouts.iter().zip(&revised) {
            for (a, b) in old.cuts.iter().zip(&new.cuts) {
                if a.source != i {
                    continue;
                }
                let mut filled = old.stock;
                filled.low[old.thickness] = a.face.min(a.floor);
                filled.high[old.thickness] = a.face.max(a.floor);
                if offset > 0. {
                    filled.low[axis] = a.start;
                    filled.high[axis] = a.end.min(b.start);
                } else {
                    filled.low[axis] = a.start.max(b.end);
                    filled.high[axis] = a.end;
                }
                self.clear(edit, filled)?;
            }
        }
        Ok(revised)
    }

    fn clear(&self, edit: &Edit, added: Bounds) -> Result<()> {
        for (j, b) in edit.bounds.iter().enumerate() {
            if !self.groups.iter().any(|g| g.contains(&j))
                && (0..3).all(|k| added.high[k].min(b.high[k]) - added.low[k].max(b.low[k]) > 1e-7)
            {
                return Err(
                    format!("refit enters bounds of {:?}", edit.scene.parts[j].name).into(),
                );
            }
        }
        Ok(())
    }
}
