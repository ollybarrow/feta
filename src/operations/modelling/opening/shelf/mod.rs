//! Blind pin rows from the installed shelf edges, including alternate heights.
mod check;
mod layout;

use super::{
    super::{mesh, optional, positive, Bounds, Part, V},
    arg, candidate, index, name, normal, plate, tool, Edit, Result, Session, Shape,
};
use crate::model::{Lathe, Pocket};
use layout::{Bore, Pattern};
use serde_json::{json, Value};
use std::f64::consts::TAU;

pub(in super::super) fn descriptor(part: &Value, scene: &Value) -> Value {
    let mut d = tool("scene_fit_shelf_pins",
        "Fit four round supports per shelf and drill matching blind pin rows in two opposing sides. Check alternate levels and return ready shelf-and-pin moves. Uses Y-up boxes. Return a scene without changing the session. Keep the stock and recipe because both sides become meshes.",
        json!({"scene":scene,
            "parts":{"type":"array","items":part,"minItems":2,"maxItems":2,"uniqueItems":true,
                "description":"Two parallel blank upright sides. Infer which faces point inward."},
            "fromParts":{"type":"array","items":part,"minItems":1,"maxItems":4,"uniqueItems":true,
                "description":"Horizontal shelf boxes already sized to fit between the sides, in pin numbering order."},
            "prefix":{"type":"string","minLength":1,"maxLength":125,"description":"New pin names start with this prefix and a space, then 1, 2, ..."},
            "pinDiameterMm":{"type":"number","minimum":1,"maximum":20},
            "clearanceMm":{"type":"number","minimum":0.01,"maximum":2,"description":"Minimum radial gap in each bore."},
            "depthMm":{"description":"Blind hole depth and embedded pin length in mm.","type":"number","exclusiveMinimum":0},
            "projectionMm":{"description":"Length sticking out from each inner face in mm.","type":"number","exclusiveMinimum":0},
            "insetMm":{"description":"Distance from each shelf depth edge to its pin row in mm.","type":"number","exclusiveMinimum":0},
            "offsetsMm":{"type":"array","items":{"type":"number"},"minItems":1,"maxItems":8,"uniqueItems":true,
                "description":"Allowed vertical shifts from each installed shelf in mm. Include 0. Up to 16 shelf-level pairs."},
            "minWebMm":{"default":2,"description":"Stock behind, around and between bores in mm.",
                "type":"number","exclusiveMinimum":0}
        }), &["parts","fromParts","prefix","pinDiameterMm","clearanceMm","depthMm","projectionMm","insetMm","offsetsMm"]);
    d["inputSchema"]["examples"] = json!([{
        "scene":{"version":1,"name":"Adjustable bookcase","unit":"mm","parts":[
          {"name":"Left","shape":{"type":"box","center":[-160,150,0],"size":[18,300,180]}},
          {"name":"Right","shape":{"type":"box","center":[160,150,0],"size":[18,300,180]}},
          {"name":"Shelf","shape":{"type":"box","center":[0,150,0],"size":[300,16,180]}}]},
        "parts":["Left","Right"],"fromParts":["Shelf"],"prefix":"Peg",
        "pinDiameterMm":5,"clearanceMm":0.1,"depthMm":10,"projectionMm":10,
        "insetMm":37,"offsetsMm":[-32,0,32],"minWebMm":3
    }]);
    d
}

const SIDES: usize = 64;

impl Pattern {
    fn pin(&self, bore: &Bore, name: String) -> Part {
        let mut axis = [0.; 3];
        axis[self.axis] = bore.direction;
        let (a, b, r) = (-self.depth, self.projection, self.radius);
        Part {
            name,
            color: Some("#A2B0B9".into()),
            shape: Shape::Lathe(Lathe {
                origin: bore.center,
                axis,
                segments: SIDES,
                closed: false,
                profile: vec![[a, 0.], [a, r], [b, r], [b, 0.]],
            }),
            material: None,
        }
    }

    fn drill(&self, side: &mut Part, rows: &[Bore]) -> Result<Vec<Pocket>> {
        let spec = plate(&mut side.shape, self.axis)?;
        let [u, v, k] = spec.plane.axes();
        let mut cuts: Vec<_> = rows
            .iter()
            .map(|b| {
                let ring = (0..SIDES)
                    .map(|i| {
                        let (sin, cos) = (i as f64 * TAU / SIDES as f64).sin_cos();
                        [b.center[u] + self.rim * cos, b.center[v] + self.rim * sin]
                    })
                    .collect();
                Pocket {
                    ring,
                    floor: b.floor[k],
                    end: b.direction > 0.,
                }
            })
            .collect();
        let (raw, _) = spec.pocketed(&mut cuts)?;
        side.shape = mesh::indexed(&raw);
        Ok(cuts)
    }
}

pub(in super::super) fn solve(mut edit: Edit<'_>, args: &Value) -> Result<(Value, Session)> {
    let pattern = Pattern::new(&edit, args)?;
    let mut adjustments = Vec::new();
    let mut cuts = Vec::new();
    let mut baked = Vec::new();
    let parts = &mut edit.scene.parts;
    for (i, side) in pattern.panels.into_iter().enumerate() {
        let panel = &mut parts[side];
        cuts.push(pattern.drill(panel, &pattern.rows[i])?);
        panel
            .material
            .get_or_insert_with(Default::default)
            .keep_positions = true;
        baked.push(panel.name.clone());
    }
    for &shelf in &pattern.shelves {
        let mut names = vec![parts[shelf].name.clone()];
        for row in pattern.rows.iter().flatten().filter(|b| b.shelf == shelf) {
            if let Some(pin) = &row.pin {
                if parts.iter().any(|p| p.name == *pin) {
                    return Err(format!("pin name already exists: {pin:?}").into());
                }
                let mut part = pattern.pin(row, pin.clone());
                part.material
                    .get_or_insert_with(Default::default)
                    .keep_positions = true;
                parts.push(part);
                names.push(pin.clone());
            }
        }
        for &offset in &pattern.offsets {
            if offset != 0. {
                adjustments.push(json!({
                    "shelf":names[0],"offsetMm":offset,
                    "step":{"op":"scene_translate","args":{"parts":names,"offset":[0.,offset/1000.,0.]}}
                }));
            }
        }
    }
    let (scene, checked) = candidate(edit.scene)?;
    let bores = check::measure(&pattern, &checked, &cuts)?;
    Ok((
        json!({"scene":scene,"bakedParts":baked,"shelfPins":{
            "bores":bores,"adjustments":adjustments,"boreDiameterMm":(pattern.radius+pattern.clearance)*2000.,
            "pinLengthMm":(pattern.depth+pattern.projection)*1000.
        }}),
        checked,
    ))
}
