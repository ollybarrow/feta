use crate::operations::tool;
use serde_json::{json, Value};

fn strings() -> Value {
    json!({"type":"array","items":{"type":"string"},"minItems":1})
}

fn dimension() -> Value {
    json!({"type":["number","string","object"],"description":"Number, $parameter or formula."})
}

fn vector(n: usize) -> Value {
    json!({"type":"array","minItems":n,"maxItems":n,"items":dimension()})
}

fn profile() -> Value {
    json!({"type":"object","required":["type"],"additionalProperties":false,
        "description":"Rectangle needs size_mm. Circle needs radius_mm or a named center and rim. Polygon needs points_mm or point names in points.",
        "properties":{
            "type":{"enum":["rectangle","circle","polygon"]},
            "size_mm":vector(2),"radius_mm":dimension(),"center_mm":vector(2),
            "center":{"type":"string"},"rim":{"type":"string"},"points":strings(),
            "points_mm":{"type":"array","minItems":3,"maxItems":1024,"items":vector(2)}
        }
    })
}

fn sketch() -> Value {
    json!({
        "profile":profile(),
        "holes":{"type":"array","items":profile()},
        "plane":{"enum":["xy","xz","yz"],"default":"xy"},
        "origin_mm":vector(3),
        "require_fully_constrained":{"type":"boolean"},
        "points_mm":{"type":"object","description":"Named [u,v] guesses in the sketch plane.",
            "minProperties":1,"maxProperties":64,"additionalProperties":vector(2)},
        "constraints":{"type":"array","maxItems":256,"items":{
            "type":"object","additionalProperties":false,"required":["type","points"],
            "properties":{
                "type":{"enum":["fix","horizontal","vertical","coincident","distance","delta_u","delta_v","midpoint","on_line","point_line_distance","parallel","perpendicular","equal_length","angle"]},
                "points":strings(),"at_mm":vector(2),"label":{"type":"string"},
                "value_mm":dimension(),"value_deg":dimension()
            }
        }}
    })
}

fn design() -> Value {
    json!({"type":"object","description":"Editable CAD design in mm. Reuse the design object from a previous CAD tool.",
        "additionalProperties":false,"required":["version","units","name","features"],
        "properties":{
            "version":{"type":"integer","const":1},"units":{"type":"string","const":"mm"},
            "name":{"type":"string"},"parameters":{"type":"object","additionalProperties":dimension()},
            "features":{"type":"array","minItems":1,"maxItems":512,"items":{
                "type":"object","required":["id","op"],"properties":{
                    "id":{"type":"string"},"suppressed":{"type":"boolean"},
                    "op":{"enum":["sketch","box","cylinder","extrude","revolve","sweep","loft","linear_pattern","circular_pattern","hollow","fillet","chamfer","hole","union","subtract","intersect"]}
                }
            }},
            "outputs":strings(),
            "constraints":{"type":"array","items":{"type":"object","required":["label","left","op","right"],
                "additionalProperties":false,"properties":{"label":{"type":"string"},"left":dimension(),"right":dimension(),"op":{"enum":["<","<=","==",">=",">"]}}
            }}
        }
    })
}

fn feature(name: &str, description: &str, mut fields: Value, required: &[&str]) -> Value {
    fields["id"] = json!({"type":"string","description":"New unique feature id."});
    fields["suppressed"] = json!({"type":"boolean"});
    fields["op"] = match name {
        "create_sketch" => json!({"const":"sketch"}),
        "shell" => json!({"const":"hollow"}),
        "pattern" => json!({"enum":["linear_pattern","circular_pattern"]}),
        _ => json!({"const":name}),
    };
    let mut args = json!({"design":design(),"feature":{
        "type":"object","additionalProperties":false,"properties":fields,"required":required
    }});
    if name == "create_sketch" {
        args["name"] = json!({"type":"string","description":"New design only."});
        args["parameters"] = json!({"type":"object","description":"New design only. Use $name to reference an input.","additionalProperties":dimension()});
        tool(name, description, args, &["feature"])
    } else {
        args["outputs"] = strings();
        args["outputs"]["description"] = json!("Optionally replace the selected body ids. Existing explicit outputs are preserved otherwise.");
        tool(name, description, args, &["design", "feature"])
    }
}

fn engineering_plan() -> Value {
    json!({"type":"object","additionalProperties":false,"required":["variables"],
        "description":"Choose numeric CAD inputs and one or more acceptance tests. Lengths use mm except in motion, which uses metres.",
        "properties":{
            "variables":{"type":"object","minProperties":1,"maxProperties":12,
                "additionalProperties":{"type":"object","required":["min","max","step"],"additionalProperties":false,
                    "properties":{"min":{"type":"number"},"max":{"type":"number"},"step":{"type":"number","exclusiveMinimum":0}}}},
            "max_attempts":{"type":"integer","minimum":1,"maximum":32,"default":12},
            "tolerance_mm":tolerance(),
            "checks":{"type":"array","maxItems":128,"items":{
                "type":"object","required":["label","part","metric"],"additionalProperties":false,
                "properties":{"label":{"type":"string"},"part":{"type":"string","description":"An output body id."},
                    "metric":{"enum":["span_x_mm","span_y_mm","span_z_mm","volume_mm3","area_mm2","mass_g","solids"]},
                    "min":{"type":"number","minimum":0},"max":{"type":"number","minimum":0},
                    "density_g_cm3":{"type":"number","exclusiveMinimum":0,"description":"Only for mass_g."}
                }}},
            "manufacture":{"type":"object","required":["wall_mm","overhang_deg"],"additionalProperties":false,
                "properties":{"wall_mm":{"type":"number","exclusiveMinimum":0},"overhang_deg":{"type":"number","minimum":0,"maximum":90}}},
            "motion":{"type":"object","required":["name","duration","fps","joints","checks"],
                "description":"Fixed Feta motion plan with checks. Omit edits, dimensions, constraints and repairs."}
        }
    })
}

fn tolerance() -> Value {
    json!({"type":"number","minimum":0.00001,"maximum":1000,"default":crate::reverse::DEFAULT_MM})
}

pub(crate) fn descriptors() -> Vec<Value> {
    let overrides = json!({"type":"object","additionalProperties":{"type":"number"}});
    let format = json!({"type":"string","enum":["step","stp","iges","igs"]});
    let dir = json!({"type":"string","description":"New server directory for a full bundle and compact reply. Omit for an inline design and scene."});
    let artifact = json!({"type":"string","enum":["model.step","model.glb","preview.png"]});
    let mut engineering_artifact = artifact.clone();
    engineering_artifact["enum"]
        .as_array_mut()
        .unwrap()
        .push(json!("motion.glb"));
    vec![
        feature("create_sketch","Start or append a sketch. Returns an editable design and resolved feature in mm. Example feature {\"id\":\"disc\",\"profile\":{\"type\":\"circle\",\"radius_mm\":12}}.",
            sketch(),&["id","profile"]),
        tool("solve_sketch","Solve sketch points offline. Inspect sketches[].solver for residuals and degrees of freedom. Filter by id after solving.",
            json!({"design":design(),"id":{"type":"string"},"overrides":overrides}), &["design"]),
        feature("extrude","Append a signed extrusion in mm. Pass the returned design to cad_rebuild for solids.",
            json!({"sketch":{"type":"string"},"distance_mm":dimension()}), &["id","sketch","distance_mm"]),
        feature("revolve","Append a revolution around local sketch axis u or v. The profile must lie on one side of the axis.",
            json!({"sketch":{"type":"string"},"axis":{"enum":["u","v"]},"angle_deg":dimension()}),&["id","sketch","axis"]),
        feature("sweep","Sweep along a world XYZ path beginning at the sketch origin, normal to its plane. Optional bend_radius_mm rounds corners.",
            json!({"sketch":{"type":"string"},"path_mm":{"type":"array","minItems":2,"maxItems":128,"items":vector(3)},"bend_radius_mm":dimension()}),
            &["id","sketch","path_mm"]),
        feature("loft","Append a solid between ordered sketches on parallel planes. Set ruled for linear spans.",
            json!({"sketches":{"type":"array","minItems":2,"maxItems":64,"items":{"type":"string"}},"ruled":{"type":"boolean"}}), &["id","sketches"]),
        feature("shell","Hollow a solid inward. Specify opening to remove the outermost planar face in a direction.",
            json!({"target":{"type":"string"},"opening":{"enum":["+x","-x","+y","-y","+z","-z"]},"thickness_mm":dimension()}),
            &["id","target","thickness_mm"]),
        feature("pattern","Append a linear_pattern with step_mm or circular_pattern with optional axis and origin_mm. Count includes the original.",
            json!({"target":{"type":"string"},"count":dimension(),"step_mm":vector(3),"axis":{"enum":["x","y","z"]},"origin_mm":vector(3)}),
            &["id","op","target","count"]),
        tool("edit_feature","Apply edits together, then toggle suppression and override inputs. Returns an editable design. Use edits to insert, replace, remove or move features.",
            json!({"design":design(),"overrides":overrides,"suppress":strings(),"enable":strings(),
                "edits":{"type":"array","minItems":1,"maxItems":512,"items":{
                    "type":"object","required":["op"],"additionalProperties":false,"properties":{
                        "op":{"enum":["insert","replace","remove","move","parameter","outputs"]},
                        "feature":{"type":"object","required":["id","op"]},"id":{"type":"string"},
                        "after":{"type":["string","null"]},"name":{"type":"string"},"value":dimension(),"ids":strings()
                    }
                }}
            }),&["design"]),
        tool("rollback","Return a copy truncated through the selected body id. Keep the source design to retain later features.",
            json!({"design":design(),"through":{"type":"string"}}),&["design","through"]),
        tool("cad_history","Resolve the entire CAD history, including formulas and dependencies, without a CAD backend.",
            json!({"design":design(),"overrides":overrides}),&["design"]),
        tool("cad_build","Build precision STEP or IGES with Open CASCADE. Supply a design, or omit it to use the current native scene with an optional operations plan. Returns a file.",
            json!({"design":design(),"overrides":overrides,"format":format,
                "path":{"type":"string","description":"New server file instead of inline bytes."},
                "plan":{"type":"object","required":["operations"],"additionalProperties":false,
                    "properties":{"operations":{"type":"array","maxItems":512,"items":{"type":"object","required":["op","target"]}}}}
            }),&[]),
        tool("cad_import","Import a self-contained STEP or IGES file using Open CASCADE. Use load to adopt the returned scene.",
            json!({"format":format,"dataBase64":{"type":"string","minLength":1},"toleranceMm":tolerance()}),&["format","dataBase64"]),
        tool("cad_rebuild","Replay a CAD design through STEP with Open CASCADE. Select one inline artifact or a full output directory.",
            json!({"design":design(),"overrides":overrides,"dir":dir,"artifact":artifact,"toleranceMm":tolerance()}), &["design"]),
        tool("run_engineering_loop","Test bounded CAD changes against fixed measurement, manufacturing and motion checks using Open CASCADE. Returns passing geometry only.",
            json!({"design":design(),"plan":engineering_plan(),"dir":dir,"artifact":engineering_artifact}),&["design","plan"]),
    ]
}
