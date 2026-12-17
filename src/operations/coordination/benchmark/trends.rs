use super::{grade, json, model_schema, seed_schema, suite, tool, Fault, Record, Value, VERSION};
use std::collections::BTreeMap;

const MAX_RECORDS: usize = 64;

pub(in super::super) fn comparison() -> Value {
    let mut d=tool("compare_benchmarks",
        "Re-score chronological benchmark records with the same suite and seed. Report score trends and per-case gains or regressions. Labels are supplied by the caller.",
        json!({"records":{"type":"array","minItems":2,"maxItems":MAX_RECORDS,
            "items":{"type":"object","required":["suite","seed","model","answers"],"additionalProperties":false,
                "properties":{"suite":{"type":"string","enum":[VERSION]},"seed":seed_schema(),"model":model_schema(),"answers":{"type":"object"}}}
        }}), &["records"]);
    d["inputSchema"]["examples"] = json!([{"records":[
        {"suite":VERSION,"seed":1,"model":"demo-a","answers":{}},
        {"suite":VERSION,"seed":1,"model":"demo-b","answers":{"rail":{"lengthMm":190,"floorMm":15}}}
    ]}]);
    d
}

#[derive(Default)]
struct Summary {
    scores: Vec<f64>,
    counts: BTreeMap<String, u64>,
}

pub(in super::super) fn compare(mut args: Value) -> Result<Value, Fault> {
    let rows = args["records"]
        .as_array_mut()
        .ok_or("expected records array")?;
    if !(2..=MAX_RECORDS).contains(&rows.len()) {
        return Err("compare 2 to 64 benchmark records".into());
    }
    let records: Vec<Record> = rows
        .iter_mut()
        .map(|r| serde_json::from_value(r.take()))
        .collect::<Result<_, _>>()?;
    let seed = records[0].seed;
    if records.iter().any(|r| r.seed != seed) {
        return Err("use matching seeds for paired comparisons".into());
    }
    let cases = suite::build(seed)?;
    let mut trend = Vec::new();
    let mut models = BTreeMap::<&str, Summary>::new();
    let mut previous: Option<(f64, Vec<bool>)> = None;
    for r in &records {
        let report = grade(&cases, r)?;
        let percent = report["scorePercent"].as_f64().unwrap();
        let model = models.entry(&r.model).or_default();
        model.scores.push(percent);
        let mut improvements = Vec::new();
        let mut regressions = Vec::new();
        let mut flags = Vec::new();
        for (index, case) in cases.iter().enumerate() {
            let passed = report["cases"][index]["pass"] == true;
            *model.counts.entry(case.id.to_owned()).or_default() += u64::from(passed);
            flags.push(passed);
            if let Some((_, old)) = &previous {
                if passed && !old[index] {
                    improvements.push(case.id);
                }
                if !passed && old[index] {
                    regressions.push(case.id);
                }
            }
        }
        let delta = previous.as_ref().map(|(old, _)| percent - old);
        trend.push(
            json!({"model":r.model,"scorePercent":percent,"changePoints":delta,
            "gained":improvements,"lost":regressions}),
        );
        previous = Some((percent, flags));
    }
    let summaries: Vec<_> = models
        .iter()
        .map(|(label, model)| {
            let scores = &model.scores;
            json!({"model":label,"runs":scores.len(),"casePasses":model.counts,
          "meanPercent":scores.iter().sum::<f64>()/scores.len() as f64,
          "firstPercent":scores.first(),"lastPercent":scores.last()})
        })
        .collect();
    Ok(
        json!({"suite":VERSION,"seed":seed,"trend":trend,"models":summaries,
        "scope":"Paired task outcomes in input order. Labels and provenance are not authenticated."}),
    )
}
