//! Keep the editable document separate from the resolved build graph. Only
//! validated numbers, shape types and backward references reach Open CASCADE.
use super::{
    edit::Options,
    feature::{self, Kind},
    Fault, MAX_SCENE_BYTES,
};
use crate::{model::valid_name, params};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Design {
    version: u32,
    name: String,
    units: String,
    #[serde(default)]
    pub parameters: Map<String, Value>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    constraints: Vec<Value>,
    pub features: Vec<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outputs: Option<Vec<String>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Constraint {
    label: String,
    left: f64,
    op: String,
    right: f64,
}

fn constraints(values: &Value) -> Result<(), Fault> {
    for raw in values.as_array().ok_or("expected constraints array")? {
        if !raw.is_object() {
            return Err("expected a constraint object".into());
        }
        let c: Constraint = serde_json::from_value(raw.clone())?;
        if !valid_name(&c.label) {
            return Err("constraint requires a nonempty label of at most 128 bytes".into());
        }
        // Absorb arithmetic round-off, e.g. 0.1 + 0.2 == 0.3. This is
        // independent of manufacturing allowances or mesh deflection.
        let equal = (c.left - c.right).abs() <= 1e-12 * c.left.abs().max(c.right.abs()).max(1.);
        let pass = match c.op.as_str() {
            ">" => !equal && c.left > c.right,
            "<" => !equal && c.left < c.right,
            "<=" => equal || c.left < c.right,
            ">=" => equal || c.left > c.right,
            "==" => equal,
            _ => return Err(format!("unknown constraint operator {:?}", c.op).into()),
        };
        if !pass {
            return Err(Fault {
                code: "dimension_constraint".into(),
                message: format!(
                    "constraint {:?} failed: {} {} {}",
                    c.label, c.left, c.op, c.right
                ),
                report: Some(raw.clone()),
            });
        }
    }
    Ok(())
}

fn parameter_refs<'a>(value: &'a Value, refs: &mut BTreeSet<&'a str>) {
    match value {
        Value::String(s) if s.starts_with('$') && !s.starts_with("$$") => {
            refs.insert(&s[1..]);
        }
        Value::Object(o) => o.values().for_each(|v| parameter_refs(v, refs)),
        Value::Array(a) => a.iter().for_each(|v| parameter_refs(v, refs)),
        _ => {}
    }
}

impl Design {
    fn ids(&self) -> Result<Vec<&str>, Fault> {
        if !(1..=512).contains(&self.features.len()) {
            return Err("expected 1 to 512 CAD features".into());
        }
        let mut seen = BTreeSet::new();
        let mut ids = Vec::new();
        for (i, f) in self.features.iter().enumerate() {
            let id = f["id"]
                .as_str()
                .filter(|s| valid_name(s) && !s.starts_with('$'))
                .ok_or_else(|| format!("feature {} requires a valid id", i + 1))?;
            if !seen.insert(id) {
                return Err(format!("duplicate feature id {id:?}").into());
            }
            ids.push(id);
        }
        Ok(ids)
    }

    fn resolve(&self, options: &Options) -> Result<Value, Fault> {
        // Naming the inputs also gives expression errors their feature id.
        let ids = self.ids()?;
        let mut plan = json!({"parameters":self.parameters, "constraints":self.constraints});
        for (id, raw) in ids.iter().zip(&self.features) {
            plan[format!("feature {id:?}")] = raw.clone();
        }
        let (mut resolved, values) = params::resolve(&plan, &options.overrides)?;
        constraints(&resolved["constraints"])?;
        let mut seen: BTreeMap<&str, (Kind, bool)> = BTreeMap::new();
        let mut rows = Vec::new();
        let mut last_body = None;
        for (id, raw) in ids.into_iter().zip(&self.features) {
            let mut data = resolved[format!("feature {id:?}")].take();
            let solver = super::sketch::resolve(&mut data).map_err(|mut e| {
                e.message = format!("feature {id:?}: {}", e.message);
                e
            })?;
            let feature = feature::parse(data).map_err(|e| format!("feature {id:?}: {e}"))?;
            let suppressed = feature.data["suppressed"] == true;
            let mut dependencies = Vec::new();
            for (dep, expected) in &feature.dependencies {
                let Some(&(kind, available)) = seen.get(dep.as_str()) else {
                    return Err(
                        format!("feature {id:?} requires an earlier feature {dep:?}").into(),
                    );
                };
                if kind != *expected {
                    return Err(
                        format!("feature {id:?} requires {dep:?} to be a {expected:?}").into(),
                    );
                }
                // A suppressed modifier still uses its target. Other inputs
                // must exist in the history but need not produce geometry.
                if !available && (!suppressed || feature.passthrough.as_ref() == Some(dep)) {
                    return Err(
                        format!("feature {id:?} depends on suppressed feature {dep:?}").into(),
                    );
                }
                dependencies.push(dep);
            }
            let available = !suppressed || feature.passthrough.is_some();
            if feature.kind == Kind::Body && available {
                last_body = Some(id);
            }
            seen.insert(id, (feature.kind, available));
            let mut refs = BTreeSet::new();
            parameter_refs(raw, &mut refs);
            let mut row = json!({"id":id, "op":feature.data["op"], "depends_on":dependencies,
                "parameters":refs, "status": if suppressed {"suppressed"} else {"ready"},
                "resolved":feature.data});
            if let Some(solver) = solver {
                row["solver"] = solver;
            }
            rows.push(row);
        }
        let outputs = self
            .outputs
            .clone()
            .unwrap_or_else(|| last_body.into_iter().map(str::to_owned).collect());
        if self.outputs.is_some() && outputs.is_empty() {
            return Err("explicit outputs must select at least one body".into());
        }
        let mut selected = BTreeSet::new();
        for id in &outputs {
            if seen.get(id.as_str()) != Some(&(Kind::Body, true)) {
                return Err(format!("output {id:?} is not an available body").into());
            }
            if !selected.insert(id) {
                return Err(format!("duplicate output {id:?}").into());
            }
        }
        Ok(
            json!({"name":self.name,"version":self.version,"units":self.units,"parameters":values,
            "constraints":resolved["constraints"],"features":rows,"outputs":outputs}),
        )
    }
}

pub(super) struct History {
    source: Design,
    pub report: Value,
}

impl History {
    pub fn new(value: Value, mut options: Options) -> Result<Self, Fault> {
        if !value.is_object() {
            return Err("expected a CAD design object".into());
        }
        if value.get("outputs").is_some_and(Value::is_null) {
            return Err("outputs must be an array of body ids".into());
        }
        let mut source: Design = serde_json::from_value(value)?;
        if source.version != 1 || source.units != "mm" || !valid_name(&source.name) {
            return Err("CAD design requires version 1, a valid name and units \"mm\"".into());
        }
        // Don't allow an ambiguous edit or rollback on duplicate IDs.
        source.ids()?;
        options.apply(&mut source)?;
        let report = source.resolve(&options)?;
        // Only numeric inputs can be overridden. Keep all authored formulas.
        for (name, number) in options.overrides {
            source.parameters.insert(name, Value::from(number));
        }
        Ok(Self { source, report })
    }

    pub fn document(&self) -> Result<Vec<u8>, Fault> {
        let bytes = serde_json::to_vec_pretty(&self.source)?;
        if bytes.len() as u64 > MAX_SCENE_BYTES {
            return Err("edited CAD design exceeds 8 MiB".into());
        }
        Ok(bytes)
    }

    pub fn build(&mut self, ext: &str) -> Result<Vec<u8>, Fault> {
        if self.report["outputs"] == json!([]) {
            return Err("CAD build requires at least one available body".into());
        }
        let rows = self.report["features"].as_array().unwrap();
        let features: Vec<_> = rows.iter().map(|row| &row["resolved"]).collect();
        let job = json!({"features":features,"outputs":self.report["outputs"]});
        let (bytes, mut result) = super::build_job(job, ext)?;
        let stats = result["features"]
            .as_array_mut()
            .ok_or("missing CAD measurements")?;
        let rows = self.report["features"].as_array_mut().unwrap();
        if stats.len() != rows.len() {
            return Err("incomplete CAD measurements".into());
        }
        for (row, stat) in rows.iter_mut().zip(stats) {
            if row["id"] != stat["id"] {
                return Err("unexpected CAD feature in report".into());
            }
            row.as_object_mut()
                .unwrap()
                .append(stat.as_object_mut().ok_or("invalid CAD measurements")?);
        }
        self.report["format"] = json!(ext);
        self.report["parts"] = result["parts"].take();
        Ok(bytes)
    }
}
