use super::{json, Fault, Kit};

type Cut = ([f64; 2], [f64; 2], bool);

impl Kit {
    pub(super) fn panel(
        &mut self,
        id: &str,
        size: [f64; 2],
        y: [f64; 2],
        cuts: &[Cut],
        color: &str,
    ) -> Result<(), Fault> {
        let mut profiles = Vec::new();
        for (i, &(center, span, circle)) in cuts.iter().enumerate() {
            if (0..2).any(|j| center[j].abs() + span[j] * 0.5 > size[j] * 0.5 - self.min_web + 1e-9)
            {
                return Err(format!("{id}: cut {} leaves insufficient edge stock", i + 1).into());
            }
            for &(other, delta, _) in &cuts[..i] {
                if (0..2).all(|j| {
                    (center[j] - other[j]).abs() < (span[j] + delta[j]) * 0.5 + self.min_web - 1e-9
                }) {
                    return Err(format!(
                        "{id}: cutouts overlap or leave less than {} mm of stock",
                        self.min_web
                    )
                    .into());
                }
            }
            profiles.push(if circle {
                // Every panel starts with the same through-bolt pattern. Inner
                // mounting holes have a separate shared drill diameter.
                let drill = if i < 4 { "$bolt_drill" } else { "$mount_drill" };
                json!({"type":"circle","radius_mm":{"$div":[drill,2]},"center_mm":center})
            } else {
                json!({"type":"rectangle","size_mm":span,"center_mm":center})
            });
        }
        let sketch = format!("{id}_outline");
        let (origin, depth) = match id {
            "frame" => (json!("$thickness"), "$clear_height"),
            "lid" => (
                json!({"$add":["$thickness", "$clear_height"]}),
                "$thickness",
            ),
            _ => (json!(0), "$thickness"),
        };
        self.features.push(
            json!({"id":sketch,"op":"sketch","plane":"xz","origin_mm":[0,origin,0],
            "profile":{"type":"rectangle","size_mm":size},"holes":profiles}),
        );
        self.features
            .push(json!({"id":id,"op":"extrude","sketch":sketch,"distance_mm":depth}));
        self.parts.push(crate::electronics::drilled_panel(
            id, size, y, cuts, color, self.metal,
        )?);
        self.bom.push(json!({"name":id,"quantity":1,"blankMm":[size[0],y[1]-y[0],size[1]],"cutouts":cuts.len()}));
        Ok(())
    }
}

pub(super) fn drills(cuts: &mut Vec<Cut>, [x, z]: [f64; 2], d: f64) {
    for a in [-0.5, 0.5] {
        for b in [-0.5, 0.5] {
            cuts.push(([x * a, z * b], [d, d], true));
        }
    }
}
