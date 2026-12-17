use super::{specs, tool, Fault};
use serde_json::{json, Value};

fn count_range(name: &str) -> Option<(u64, u64)> {
    Some(match name {
        "sides" => (3, 256),
        "fins" => (2, 128),
        "fingers" => (1, 127),
        "spokes" => (3, 32),
        "teeth" => (18, 64),
        "rack_teeth" => (1, 128),
        "turns" => (1, 8),
        "rows" | "columns" => (1, 16),
        _ => return None,
    })
}

fn length_or_angle_range(name: &str) -> (f64, f64) {
    match name {
        "spoke_angle_deg" => (0.1, 120.),
        "sweep_deg" => (1., 359.),
        _ => (0.001, 1_000_000.),
    }
}

pub(super) fn dimension(args: &Value, name: &str) -> Result<f64, Fault> {
    if let Some((lo, hi)) = count_range(name) {
        let count = args[name]
            .as_u64()
            .filter(|x| (lo..=hi).contains(x))
            .ok_or_else(|| format!("{name} must be an integer from {lo} to {hi}"))?;
        Ok(count as f64)
    } else {
        let (lo, hi) = length_or_angle_range(name);
        Ok(args[name]
            .as_f64()
            .filter(|x| (lo..=hi).contains(x))
            .ok_or_else(|| format!("{name} must be a number from {lo} to {hi}"))?)
    }
}

pub(in crate::operations) fn descriptors() -> Vec<Value> {
    specs()
        .map(|spec| {
            let mut properties = json!({
                "design":{"type":"object","description":"Optional CAD design to append to."},
                "id":{"type":"string","default":"outline","description":"New sketch ID."},
                "plane":{"type":"string","enum":["xy","xz","yz"],"default":"xy"},
                "origin_mm":{"type":"array","minItems":3,"maxItems":3,"items":{"type":"number"}}
            });
            let mut example = json!({});
            let mut required = Vec::new();
            for &(name, value) in spec.dimensions {
                if let Some((lo, hi)) = count_range(name) {
                    properties[name] = json!({"type":"integer","minimum":lo,"maximum":hi});
                    example[name] = json!(value as u64);
                } else {
                    let (lo, hi) = length_or_angle_range(name);
                    properties[name] = json!({"type":"number","minimum":lo,"maximum":hi});
                    example[name] = json!(value);
                }
                required.push(name);
            }
            let description = format!(
                "{} Returns a CAD sketch, design and measurements in mm.",
                spec.description
            );
            let mut row = tool(spec.name, &description, properties, &required);
            row["inputSchema"]["examples"] = json!([example]);
            row
        })
        .collect()
}
