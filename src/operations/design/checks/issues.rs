use super::{json, Value};

pub(in super::super) fn findings(report: &Value) -> Vec<Value> {
    let mut out = Vec::new();
    for (index, c) in report["checks"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
    {
        if c["pass"] == true {
            continue;
        }
        let advice=match c["metric"].as_str(){
            _ if c["actual"].is_null()=>"Check the measurement error, part names and surface closure.",
            Some("cost"|"mass_g"|"volume_mm3"|"beam_mass_g") if c["reason"]=="below_min" =>"Check material inputs and increase the section or stock volume to reach the minimum.",
            Some("clearance_mm")=>"Check mating faces and adjust the gap between the named parts.",
            Some("cost"|"mass_g"|"volume_mm3"|"beam_mass_g")=>"Reduce stock volume or reassess material choice. Recheck strength before accepting the change.",
            Some("safety_factor"|"max_deflection_mm"|"peak_stress_mpa")=>"Inspect the critical section, section depth and support reactions.",
            Some("interference_pairs")=>"Check containment and unintended mates.",

            _=>"Inspect the parameter binding for this dimension and retain the specified bound.",
        };
        let target = if c["reason"] == "below_min" {
            &c["min"]
        } else {
            &c["max"]
        };
        let delta = target
            .as_f64()
            .zip(c["actual"].as_f64())
            .map(|(v, x)| v - x);
        out.push(json!({"code":"requirement","index":index,"metric":c["metric"],"part":c["part"],"reason":c["reason"],
          "actual":c["actual"],"changeToLimit":delta,"recommendation":advice}));
    }
    if report["interference"]["count"].as_u64().unwrap_or(0) > 0 {
        for hit in report["interference"]["hits"]
            .as_array()
            .into_iter()
            .flatten()
        {
            let mut pair = [
                hit["a"].as_str().unwrap_or_default(),
                hit["b"].as_str().unwrap_or_default(),
            ];
            pair.sort_unstable();
            out.push(json!({"code":"contact","pair":pair,"kind":hit["kind"],"recommendation":"Confirm intended contacts. Inspect this intersecting or contained pair."}));
        }
    }
    for issue in report["manufacture"]["issues"]
        .as_array()
        .into_iter()
        .flatten()
    {
        out.push(json!({"code":"manufacture","part":issue["part"],"issues":issue["issues"],"evidence":issue,"recommendation":"Inspect the flagged segment and adjust geometry or build orientation."}));
    }
    if report["loadCase"]["pass"] == false {
        out.push(json!({"code":"load","failures":report["loadCase"]["failures"],"advice":report["loadCase"]["advice"],"section":report["loadCase"]["criticalSection"]}));
    }
    if report["visual"]["pass"] == false {
        out.push(json!({"code":"visibility","issues":report["visual"]["issues"],"recommendation":"Check view framing, hidden parts and reference scale with inspect_views."}));
    }
    out
}

pub(super) fn same_issue(a: &Value, b: &Value) -> bool {
    ["code", "index", "part", "reason", "pair", "kind"]
        .iter()
        .all(|&key| a[key] == b[key])
        && ["issues", "failures"].iter().all(|&key| {
            a[key]
                .as_array()
                .into_iter()
                .flatten()
                .all(|issue| b[key].as_array().is_some_and(|prior| prior.contains(issue)))
        })
}
