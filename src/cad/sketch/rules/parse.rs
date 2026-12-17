use super::{Relation, Rule, Rules};
use crate::model::valid_name;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

impl Rule {
    fn parse(
        mut raw: Value,
        label: String,
        indices: &BTreeMap<String, usize>,
    ) -> Result<Self, String> {
        let kind = raw["type"]
            .as_str()
            .ok_or("expected a constraint type")?
            .to_owned();
        let points = raw
            .as_object_mut()
            .and_then(|o| o.remove("points"))
            .ok_or("missing points")?;
        // Deserializing fixed-size numeric fields also rejects non-numeric
        // JSON. Each relation accepts only its own dimension fields.
        let relation: Relation = serde_json::from_value(raw).map_err(|e| e.to_string())?;
        if matches!(relation, Relation::Distance { value_mm } if value_mm <= 0.) {
            return Err("distance must be positive, use coincident for zero".into());
        }
        let points = points
            .as_array()
            .ok_or("expected an array of point names")?;
        if points.len() != relation.arity() {
            return Err(format!("{kind} needs {} points", relation.arity()));
        }
        let mut offsets = [0; 4];
        for (i, point) in points.iter().enumerate() {
            let name = point.as_str().ok_or("expected a point name")?;
            let index = indices
                .get(name)
                .filter(|&&idx| idx < indices.len())
                .ok_or_else(|| format!("unknown point {name:?}"))?;
            offsets[i] = 2 * index;
        }
        // Two segments may share a vertex. Each segment must still refer
        // to two different points.
        let [a, b, c, d] = offsets;
        let repeated = match points.len() {
            2 => a == b,
            3 => a == b || a == c || b == c,
            4 => a == b || c == d,
            _ => false,
        };
        if repeated {
            return Err(format!("repeated point in {kind}"));
        }
        Ok(Self {
            label,
            kind,
            relation,
            offsets,
        })
    }
}

impl Rules {
    pub fn parse(values: Value, indices: &BTreeMap<String, usize>) -> Result<Self, String> {
        let Value::Array(values) = values else {
            return Err("sketch constraints must be an array".into());
        };
        if values.len() > 256 {
            return Err("sketch exceeds 256 constraints".into());
        }
        let mut labels = BTreeSet::new();
        let mut rules = Vec::with_capacity(values.len());
        for (i, mut raw) in values.into_iter().enumerate() {
            let fields = raw
                .as_object_mut()
                .ok_or_else(|| format!("expected constraint {} to be an object", i + 1))?;
            let label = match fields.remove("label") {
                Some(Value::String(s)) if valid_name(&s) => s,
                Some(_) => return Err(format!("invalid label for constraint {}", i + 1)),
                None => format!("constraint {}", i + 1),
            };
            if !labels.insert(label.clone()) {
                return Err(format!("duplicate sketch constraint label {label:?}"));
            }
            let rule = Rule::parse(raw, label.clone(), indices)
                .map_err(|e| format!("sketch constraint {label:?}: {e}"))?;
            rules.push(rule);
        }
        Ok(Self {
            rules,
            coordinates: indices.len() * 2,
        })
    }
}
