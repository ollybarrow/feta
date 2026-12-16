use super::{super::tool, MAX_CHECKS, MAX_OBJECTIVES, MAX_VARIANTS};
use serde_json::{json, Value};

fn criteria(objective: bool) -> Value {
    let mut properties = json!({
        "metric":{"type":"string","enum":["span_x_mm","span_y_mm","span_z_mm","area_mm2","volume_mm3","mass_g","cost","triangles","parts","clearance_mm","interference_pairs","safety_factor","max_deflection_mm","peak_stress_mpa","beam_mass_g"]},
        "label":{"type":"string"},
        "part":{"type":"string","description":"Exact part name. Omit for the whole scene."},
        "other":{"type":"string","description":"Second part for clearance_mm."}
    });
    let mut schema = json!({"type":"object","additionalProperties":false,"required":["metric"]});
    if objective {
        properties["direction"] = json!({"type":"string","enum":["min","max"]});
        schema["required"] = json!(["metric", "direction"]);
    } else {
        properties["min"] = json!({"type":"number","minimum":0});
        properties["max"] = properties["min"].clone();
        schema["anyOf"] = json!([{"required":["min"]},{"required":["max"]}]);
    }
    schema["properties"] = properties;
    let max = if objective {
        MAX_OBJECTIVES
    } else {
        MAX_CHECKS
    };
    json!({"type":"array","items":schema,"maxItems":max})
}

pub(in crate::operations) fn descriptors() -> Vec<Value> {
    let mut beam = super::super::structural::descriptors()
        .into_iter()
        .find(|d| d["name"] == "simulate_load")
        .expect("registered simulate_load")["inputSchema"]
        .take();
    beam["properties"]
        .as_object_mut()
        .unwrap()
        .remove("ifRevision");
    beam["description"] = json!("Fixed simulate_load input. Each candidate must pass.");
    let mut props = json!({
        "loadCase":beam,
        "requirements":criteria(false),
        "densityGcm3":{"type":"number","exclusiveMinimum":0,"description":"Uniform solid density for mass_g and cost."},
        "costPerKg":{"type":"number","minimum":0,"description":"Material price for cost."},
        "manufacture":{"type":"object","additionalProperties":false,"required":["wallMm","overhangDeg"],"properties":{
            "wallMm":{"type":"number","exclusiveMinimum":0},
            "overhangDeg":{"type":"number","minimum":0,"maximum":90}
        }}
    });
    let mut tools = vec![
        tool("verify_requirements","Test fixed bounds, a beam load case or a manufacture screen on the current scene. Spans and gaps are in mm. Returns measured checks and pass.",props.clone(),&[]),
        tool("review_design","Run geometry, contact and manufacturing reviews independently on the current scene. Returns findings and corrective advice. Defaults to 0.8 mm walls and 45 degree overhangs.",props.clone(),&[]),
    ];
    props["objectives"] = criteria(true);
    props["objectives"]["minItems"] = json!(1);
    props["objectives"]["description"] =
        json!("In priority order. Hard requirements always take precedence.");
    props["includeScene"] = json!({"type":"boolean","description":"Return a passing winner as scene and groups for explicit adoption."});
    props["plan"] = json!({"type":"object","description":"Native parametric plan with parameters, dimensions, edits and constraints in metres."});
    props["groups"] =
        json!({"type":"object","description":"Optional semantic groups of the source scene."});
    let mut compare = props.clone();
    compare["variants"] = json!({"type":"array","minItems":2,"maxItems":MAX_VARIANTS,"items":{
        "type":"object","additionalProperties":false,"required":["name"],
        "properties":{"name":{"type":"string"},"scene":{"type":"object"},"overrides":{"type":"object","additionalProperties":{"type":"number"}}},
        "oneOf":[{"required":["scene"]},{"required":["overrides"]}]
    }});
    tools.push(tool("compare_variants","Rank explicit scenes or parametric overrides of the current scene by fixed tests then ordered objectives. Returns ranking and Pareto set.",compare,&["variants","objectives"]));
    props["variables"] = json!({"type":"object","minProperties":1,"maxProperties":8,
        "description":"Map plan input names to arrays of distinct values. The product must contain 2 to 64 settings.",
        "additionalProperties":{"type":"array","minItems":1,"maxItems":MAX_VARIANTS,"uniqueItems":true,"items":{"type":"number"}}});
    tools.push(tool("optimise_design","Search a bounded grid of numeric parameter overrides. Evaluate each from the original scene. Return only feasible winners, plus diagnostics for rejected candidates.",props,&["plan","variables","objectives"]));
    tools
}
