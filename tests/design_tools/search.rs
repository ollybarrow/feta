use super::{call, example, rejects};
use serde_json::json;

#[test]
fn deterministic_search_ranks_only_feasible_designs_and_tracks_tradeoffs() {
    let mut a = example("generate_alternatives");
    a["budget"] = json!(256);
    a["objectives"] =
        json!([{"metric":"volume_mm3","direction":"min"},{"metric":"span_y_mm","direction":"max"}]);
    let r = call("generate_alternatives", a.clone());
    assert_eq!(r["evaluated"], 256);
    assert_eq!(
        r["pareto"].as_array().unwrap().len(),
        r["passed"].as_u64().unwrap() as usize
    );
    assert_eq!(r["alternatives"].as_array().unwrap().len(), 2);
    assert_eq!(r["ranking"][0], r["best"]["name"]);
    assert_eq!(r, call("generate_alternatives", a));
    let mut compare = example("compare_prototypes");
    assert_eq!(
        call("compare_prototypes", compare.clone())["ranking"],
        json!(["deep"])
    );
    compare["prototypes"][1]["name"] = json!("THIN");
    rejects("compare_prototypes", compare);
}

#[test]
fn search_rejects_invalid_ranges_budgets_and_scene_substitution() {
    let base = example("generate_alternatives");
    for patch in [
        json!({"ranges":{"unknown":[0,1]}}),
        json!({"ranges":{"height":[0.01,0.02]}}),
        json!({"ranges":{"height":[0.002,0.002]}}),
        json!({"budget":513}),
        json!({"budget":65,"visual":{}}),
        json!({"visual":{"scene":base["scene"]}}),
        json!({"visual":{"autoCorrect":true}}),
        json!({"objectives":[]}),
    ] {
        let mut a = base.clone();
        a.as_object_mut()
            .unwrap()
            .extend(patch.as_object().unwrap().clone());
        rejects("generate_alternatives", a);
    }
}

#[test]
fn integer_shape_controls_are_sampled_as_integers() {
    let mut a = example("repair_until_valid");
    a["scene"]["parts"][0]["shape"] = json!({"type":"radial_pattern","axis":[0,1,0],"count":2,
        "shape":{"type":"box","size":[0.01,0.01,0.01],"center":[0.03,0,0]}});
    a["ranges"] = json!({"num":[2,7]});
    a["plan"] = json!({"parameters":{"num":2},"dimensions":[{"part":"bar","path":"/shape/count","value":"$num"}]});
    a["requirements"] = json!([{"metric":"triangles","min":36,"max":36}]);
    let r = call("repair_until_valid", a);
    assert_eq!(r["best"]["overrides"]["num"], 3.);
    assert_eq!(r["measured"], r["evaluated"]);
}
