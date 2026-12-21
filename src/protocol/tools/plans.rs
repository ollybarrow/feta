use super::{json, tool, Value};

pub(crate) fn motion_groups_schema() -> Value {
    json!({"type":"object","description":"Optional group map from history checkout.",
        "additionalProperties":{"type":"object","required":["role"],"additionalProperties":false,
            "properties":{
                "role":{"type":"string"},"members":{"type":"array","items":{"type":"string"}},
                "parent":{"type":["string","null"]},"locked":{"type":"boolean"}
            }
        }
    })
}

fn inputs(revision: &Value) -> Value {
    let axis = json!({"enum":["x","y","z"]});
    let anchor = json!({"enum":["min","center","max"]});
    let number = json!({"type":["number","string","object"]});
    json!({
        "ifRevision": revision,
        "overrides":{"type":"object","additionalProperties":{"type":"number"},
            "description":"Override numeric inputs. Derived values update automatically."},
        "groups": motion_groups_schema(),
        "plan":{"type":"object","additionalProperties":false,"properties":{
            "parameters":{"type":"object",
                "description":"Named numbers and formulas. Use $name or e.g. {\"$mul\":[2,\"$name\"]} anywhere a number belongs."},
            "dimensions":{"type":"array","items":{
                "type":"object","required":["part","path","value"],"additionalProperties":false,
                "properties":{
                    "part":{"type":"string","description":"Exact part name."},
                    "path":{"type":"string","description":"JSON Pointer to a numeric part field, e.g. /shape/size/0."},
                    "value":{"type":["number","string","object"]}
                }
            }},
            "edits":{"type":"array","items":{"type":"object"},
                "description":"Semantic operations after dimensions, e.g. transform(select,offset?,scale?,pivot?) or put(part)."},
            "constraints":{"type":"array",
                "description":"After edits, match sizes then align world bounds of exact part names. Dependencies must be acyclic. Offsets are signed metres.",
                "items":{"type":"object","required":["type","target","reference","axis"],
                    "additionalProperties":false,
                    "properties":{
                        "type":{"enum":["align","match_size"]},
                        "target":{"type":"string"},"reference":{"type":"string"},
                        "axis":axis,"offset":number,
                        "anchor":anchor,"reference_anchor":anchor,
                        "reference_axis":axis,"factor":number,
                        "uniform":{"type":"boolean","description":"Scale the whole target proportionally. Required for lathe, loft and radial_pattern."}
                    },
                    "if":{"properties":{"type":{"const":"align"}}},
                    "then":{"properties":{"reference_axis":false,"factor":false,"uniform":false}},
                    "else":{"properties":{"anchor":false,"reference_anchor":false}}
                }
            }
        }}
    })
}

pub(super) fn parametric(revision: &Value) -> Value {
    tool("parametric",
        "Build a variant without changing the session. Returns scene, groups, resolved parameters and source revision. Call load with the returned scene to adopt it.",
        inputs(revision), &["plan"])
}

pub(super) fn animate(revision: &Value) -> Value {
    let mut args = inputs(revision);
    args["repair"] =
        json!({"type":"boolean","description":"Try plan.repairs in order when checks fail."});
    args["format"] = json!({"enum":["glb","fbx"],"default":"glb","description":"Select an animated GLB or ASCII FBX clip."});
    args["standard"] = json!({"type":"boolean","description":"Use uncompressed core glTF instead of full-detail Packed."});
    args["plan"]["required"] = json!(["name", "duration", "fps", "joints"]);
    let fields = &mut args["plan"]["properties"];
    fields["name"] = json!({"type":"string"});
    fields["duration"] =
        json!({"type":["number","string","object"],"description":"Seconds, 0.001–120."});
    fields["fps"] =
        json!({"type":["integer","string","object"],"description":"1–120 samples per second."});
    fields["joints"] = json!({
        "type":"array","minItems":1,"maxItems":120,
        "items":{"type":"object","required":["id","kind"],"properties":{
            "id":{"type":"string"},"parent":{"type":"string"},
            "kind":{"enum":["hinge","slider","link"]},
            "parts":{"type":"array","items":{"type":"string"},"description":"Names, prefix*, @group or role:ROLE. Keep selections disjoint."},
            "except":{"type":"array","items":{"type":"string"}},
            "axis":{"type":"array","description":"Nonzero direction for hinge or slider."},
            "pivot":{"type":"array","description":"Rest world point for hinge or link."},
            "end":{"type":"array","description":"Link rest endpoint. Use to for the joint moving this endpoint."},
            "to":{"type":"string"},
            "keys":{"type":"array","description":"Increasing [seconds, value] pairs. Hinge uses unwrapped degrees, slider uses metres. Links follow anchors automatically."},
            "ease":{"enum":["linear","smooth"]},
            "drive":{"type":"object","required":["joint","ratio"],"description":"Replace keys with another joint's scalar times ratio plus optional offset."},
            "limits":{"type":"array","description":"Inclusive [minimum, maximum]."}
        }}
    });
    fields["checks"] = json!({
        "type":"array","maxItems":256,"items":{"type":"object","required":["kind"]},
        "description":"travel(joint,min,max?), displacement(part,point,axis,min,max?), attachment(a,b,anchor,max), clearance(a[],b[],min,probe?), loop(max)."
    });
    fields["repairs"] = json!({"type":"array","maxItems":16,
        "items":{"type":"object","minProperties":1,"additionalProperties":{"type":"number"}},
        "description":"Alternative input overrides. Only key values and drive coefficients may change."});
    tool("animate",
        "Test a motion plan on a copy of the session. Success returns an animated GLB or FBX resource, accepted plan and report. Failed checks return error.report without a clip.",
        args,&["plan"])
}
