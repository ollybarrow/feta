//! Dimensioned components are ordinary CAD documents. Keep all relationships
//! in the document so editing a parameter also rechecks the fit constraints.
mod fasteners;
mod fittings;
mod mounts;
mod rotary;

use super::{tool, Fault};
use crate::session::Session;
use serde_json::{json, Value};

struct Recipe {
    name: &'static str,
    description: &'static str,
    // Each field and its example value define a required dimension in mm.
    // The exception, count, drives an integer CAD pattern.
    inputs: &'static [(&'static str, f64)],
    build: fn(&mut Part),
}

fn recipes() -> impl Iterator<Item = &'static Recipe> {
    [
        fasteners::PARTS,
        rotary::PARTS,
        mounts::PARTS,
        fittings::PARTS,
    ]
    .into_iter()
    .flatten()
}

pub(super) fn descriptors() -> Vec<Value> {
    recipes()
        .map(|recipe| {
            let mut fields = json!({});
            let mut args = json!({});
            let mut required = Vec::new();
            for &(key, example) in recipe.inputs {
                required.push(key);
                if key == "count" {
                    fields[key] = json!({"type":"integer","minimum":2,"maximum":128});
                    args[key] = json!(example as usize);
                } else {
                    fields[key] = json!({"type":"number","exclusiveMinimum":0});
                    args[key] = json!(example);
                }
            }
            let description = format!(
                "{} Returns an editable CAD design in mm.",
                recipe.description
            );
            let mut descriptor = tool(recipe.name, &description, fields, &required);
            descriptor["inputSchema"]["examples"] = json!([args]);
            descriptor
        })
        .collect()
}

pub(super) fn run(s: &Session, op: &str, args: Value) -> Result<Value, Fault> {
    let recipe = recipes()
        .find(|r| r.name == op)
        .ok_or("unknown component")?;
    let mut part = Part {
        parameters: args,
        constraints: Vec::new(),
        features: Vec::new(),
        outputs: Vec::new(),
    };
    for &(key, _) in recipe.inputs {
        let reference = format!("${key}");
        if key == "count" {
            // CAD validates the pattern count too. Reject zero before
            // evaluating formulas for the spacing of adjacent instances.
            if !part.parameters[key]
                .as_u64()
                .is_some_and(|v| (2..=128).contains(&v))
            {
                return Err("count must be an integer from 2 to 128".into());
            }
            part.less("Pattern has multiple members", 1, reference);
        } else {
            part.less(&format!("{key} is positive"), 0, reference);
        }
    }
    (recipe.build)(&mut part);
    if part.outputs.is_empty() {
        let id = part
            .features
            .last()
            .and_then(|f| f["id"].as_str())
            .ok_or("missing component output")?;
        part.outputs.push(id.into());
    }
    let name = op.trim_start_matches("make_").replace('_', " ");
    let design = json!({"version":1, "name":name, "units":"mm",
        "parameters":part.parameters, "constraints":part.constraints,
        "features":part.features, "outputs":part.outputs});
    let history = crate::cad::tools::run(s, "cad_history", json!({"design":design}))?;
    Ok(json!({
        "design":design, "units":"mm", "parameters":history["parameters"],
        "outputs":history["outputs"],
        "assumptions":[recipe.description,
            "Nominal geometry with plain shanks and bores. Threads and production tolerances are omitted.",
            "CAD history checked. Run cad_build or cad_rebuild to verify solids."]
    }))
}

struct Part {
    parameters: Value,
    constraints: Vec<Value>,
    features: Vec<Value>,
    outputs: Vec<String>,
}

fn add(a: impl Into<Value>, b: impl Into<Value>) -> Value {
    json!({"$add":[a.into(),b.into()]})
}

fn sub(a: impl Into<Value>, b: impl Into<Value>) -> Value {
    json!({"$sub":[a.into(),b.into()]})
}

fn scale(a: impl Into<Value>, factor: f64) -> Value {
    json!({"$mul":[a.into(),factor]})
}

fn half(a: impl Into<Value>) -> Value {
    scale(a, 0.5)
}

impl Part {
    fn less(&mut self, label: &str, left: impl Into<Value>, right: impl Into<Value>) {
        self.constraints
            .push(json!({"label":label,"left":left.into(),"op":"<","right":right.into()}));
    }

    fn derive(&mut self, key: &str, expression: Value) {
        self.parameters[key] = expression;
    }

    fn feature(&mut self, f: Value) {
        self.features.push(f);
    }

    fn cylinder(
        &mut self,
        id: &str,
        diameter: impl Into<Value>,
        y: impl Into<Value>,
        length: impl Into<Value>,
    ) {
        self.feature(
            json!({"id":id,"op":"cylinder","axis":"y","origin_mm":[0,y.into(),0],
            "radius_mm":half(diameter),"height_mm":length.into()}),
        );
    }

    fn block(&mut self, id: &str, size: Value, center: Value) {
        self.feature(json!({"id":id,"op":"box","size_mm":size,"center_mm":center}));
    }

    fn hole(&mut self, id: &str, target: &str, axis: &str, center: Value, diameter: &str) {
        self.feature(json!({"id":id,"op":"hole","target":target,"axis":axis,
            "center_mm":center,"diameter_mm":diameter}));
    }

    fn cut(&mut self, id: &str, target: &str, tool: &str) {
        self.feature(json!({"id":id,"op":"subtract","target":target,"tool":tool}));
    }

    fn join(&mut self, id: &str, target: &str, tool: &str) {
        self.feature(json!({"id":id,"op":"union","target":target,"tool":tool}));
    }

    fn pattern(&mut self, id: &str, target: &str) {
        self.feature(
            json!({"id":id,"op":"circular_pattern","axis":"y","count":"$count","target":target}),
        );
    }

    // Radius and axial height in the XY plane, revolved about Y.
    fn turn(&mut self, id: &str, points: Value) {
        let sketch = format!("{id}_section");
        self.feature(json!({"id":sketch,"op":"sketch","plane":"xy",
            "profile":{"type":"polygon","points_mm":points}}));
        self.feature(json!({"id":id,"op":"revolve","sketch":sketch,"axis":"v"}));
    }

    fn chord(&mut self, diameter: &str) {
        self.derive(
            "pitch_chord_mm",
            json!({"$mul":[diameter,{"$sin":[{"$rad":[{"$div":[180,"$count"]}]}]}]}),
        );
    }
}
