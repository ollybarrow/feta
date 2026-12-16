use super::{json, selection, variants, Value};
use crate::operations::tool;

fn spec(name: &str, about: &str, properties: Value, required: &[&str], example: Value) -> Value {
    let mut d = tool(name, about, properties, required);
    d["inputSchema"]["examples"] = json!([example]);
    d
}

pub(in crate::operations) fn descriptors() -> Vec<Value> {
    let existing = variants::descriptors();
    let mut rules = existing
        .iter()
        .find(|v| v["name"] == "verify_requirements")
        .unwrap()["inputSchema"]["properties"]
        .clone();
    rules["visual"] = json!({"type":"object","description":"Optional inspect_views gates for this geometry. Supply views, fixed framing, requiredParts or calibrated references. No scene overrides, images or autoCorrect."});
    let source = json!({"type":"object","description":"Source scene in metres. Omit for the current session."});
    let mut review = rules.clone();
    review["scene"] = source.clone();
    review["team"] = json!({"type":"object","description":"Optional built-in team review. Supply brief and optionally wire and maxSizeMm. No external workers."});
    review["physical"] = json!({"type":"object","description":"Optional validate_physical_prototype arguments with actual measurements."});
    let mut diagnostic = review.clone();
    diagnostic["baseline"] = json!({"type":"object","description":"Earlier scene for identifying regressions under the same tests."});
    let mut search = rules.clone();
    let compare = &existing
        .iter()
        .find(|v| v["name"] == "compare_variants")
        .unwrap()["inputSchema"]["properties"];
    search["objectives"] = compare["objectives"].clone();
    let mut prototypes = search.clone();
    prototypes["prototypes"] = json!({"type":"array","minItems":2,"maxItems":32,"items":{"type":"object","additionalProperties":false,
        "properties":{"name":{"type":"string","minLength":1},"scene":{"type":"object"}},"required":["name","scene"]}});
    search["scene"] = source;
    search["plan"] = compare["plan"].clone();
    search["groups"] = compare["groups"].clone();
    search["ranges"] = json!({"type":"object","minProperties":1,"maxProperties":8,"description":"Numeric plan inputs. Each range is [minimum,maximum] in its original units. Baseline must lie inside it.",
        "additionalProperties":{"type":"array","minItems":2,"maxItems":2,"items":{"type":"number"}}});
    search["budget"] = json!({"type":"integer","minimum":2,"maximum":512,"description":"Total trial budget including the baseline. Up to 64 with visual checks."});
    search["keep"] = json!({"type":"integer","minimum":1,"maximum":8,"description":"Maximum passing designs to return, within a shared response budget."});
    let mut repair = search.clone();
    repair.as_object_mut().unwrap().remove("keep");
    repair.as_object_mut().unwrap().remove("objectives");
    let fixture = |depth: f64| json!({"version":1,"name":"Bar","parts":[{"name":"bar","shape":{"type":"box","size":[0.1,depth,0.008]}}]});
    let requirement = json!([{"part":"bar","metric":"span_y_mm","min":4}]);
    let trial = json!({"scene":fixture(0.002),"plan":{"parameters":{"height":0.002},"dimensions":[{"part":"bar","path":"/shape/size/1","value":"$height"}]},
      "requirements":requirement,"ranges":{"height":[0.002,0.01]},"budget":20});
    let mut needs = selection::properties();
    for key in ["gripMm", "bolts", "volumeCm3"] {
        needs.as_object_mut().unwrap().remove(key);
    }
    let length = json!({"type":"number","minimum":0.5,"maximum":3000});
    let pair = json!({"type":"array","minItems":2,"maxItems":2,"items":length});
    vec![
        spec("select_engineering","Select compatible stock, process, class 8.8 metric through-bolts and tolerance-adjusted clearance holes from nominal engineering inputs.",selection::properties(),&[],
          json!({"axialN":6400,"bolts":4,"gripMm":18,"peakC":55,"process":"fdm","volumeCm3":75})),
        spec("design_product","Design a drilled plate, tray or electronics enclosure from a brief and explicit dimensions. Returns editable CAD, a checked assembly scene, engineering choices, cost and assembly instructions. Supply numeric requirements separately.",
          json!({"brief":{"type":"string","minLength":1,"maxLength":4096},"kind":{"type":"string","enum":["enclosure","tray","plate"]},
          "sizeMm":{"type":"array","minItems":3,"maxItems":3,"items":length,"description":"Clear interior X,Y,Z. For a plate supply overall X,Y,Z. Y is vertical."},
          "thicknessMm":{"type":"number","minimum":0.5,"maximum":50,"description":"Base and lid thickness for a tray or enclosure."},
          "mountPatternMm":pair,"mountDiameterMm":length,
          "portMm":pair,"vents":{"type":"integer","minimum":0,"maximum":20},
          "sealed":{"type":"boolean","description":"Reserve sealing lands and forbid open ports, vents and board drills. Requires physical validation."},
          "engineering":{"type":"object","additionalProperties":false,"properties":needs},
          "budget":{"type":"number","exclusiveMinimum":0,"description":"Material and specified purchased items only, in one currency."},
          "purchasedCost":{"type":"number","minimum":0,"description":"Quoted total hardware and accessory cost in the stock price currency."},
          "requirements":rules["requirements"],"visual":rules["visual"]}), &["brief"],
          json!({"brief":"Vented sensor enclosure","sizeMm":[92,28,64],"mountPatternMm":[58,49],"portMm":[14,8],"vents":4,"engineering":{"process":"fdm","peakC":55},"budget":15,"purchasedCost":3.5})),
        spec("generate_alternatives","Explore up to 512 deterministic low-discrepancy parameter combinations. Rebuild and rank viable scenes with common hard gates, ordered objectives and a Pareto front.",search,&["plan","ranges"],trial.clone()),
        spec("compare_prototypes","Retest 2 to 32 complete prototypes with identical geometry, load and optional vision tests. Return the Pareto set, ranking and a verified winner.",prototypes,&["prototypes"],
          json!({"prototypes":[{"name":"thin","scene":fixture(0.002)},{"name":"deep","scene":fixture(0.006)}],"requirements":requirement})),
        spec("repair_until_valid","Diagnose failed requirements, adjust only bounded plan inputs and independently replay the first passing model. An exhausted budget never returns a failed scene.",repair,&["plan","ranges"],trial),
        spec("review_like_engineer","Review contacts, printability, bounds, supplied loads and multi-view visibility. Includes optional physical measurements and specialist review. Never changes the source.",review,&[],
          json!({"scene":fixture(0.006),"requirements":requirement})),
        spec("investigate_failure","Identify failed checks and potential causes from measured evidence. Supply a baseline scene to separate new regressions from existing failures.",diagnostic,&[],
          json!({"scene":fixture(0.002),"baseline":fixture(0.006),"requirements":requirement}))
    ]
}
