use super::{
    suite::{self, Case, TOLERANCE, VERSION},
    tool, worker, Fault, Session,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{collections::BTreeMap, time::Instant};

const DEFAULT_SEED: u32 = 1;
const MAX_RECORDS: usize = 64;
const TASK: &str = concat!(
    "Solve each engineering challenge independently. Return exactly one JSON object with a short ",
    "summary and answers keyed by case id. Each answer maps every listed field to a JSON number, ",
    "within 0.001 absolute error. Give counts and discrete choices exactly. Do not propose commands or tools."
);

fn model_schema() -> Value {
    json!({"type":"string","minLength":1,"maxLength":80,"pattern":"^[A-Za-z0-9_.:/-]+$","description":"Model label. The operator must allow a worker model separately."})
}
fn seed_schema() -> Value {
    json!({"type":"integer","minimum":0,"maximum":u32::MAX,"default":DEFAULT_SEED})
}

pub(super) fn descriptor() -> Value {
    let mut d=tool("benchmark_agent",
        "Test an agent on eight seeded engineering problems. Challenges returns prompts. Reference runs a local control. Submitted scores answers. Worker sends the problems to one configured model adapter without the active scene.",
        json!({"backend":{"type":"string","enum":["reference","challenges","submitted","worker"],"default":"reference"},
          "seed":seed_schema(),"model":model_schema(),
          "answers":{"type":"object","description":"Submitted mode only. Map each case id to numeric answer fields."}}), &[]);
    d["inputSchema"]["examples"] = json!([{"backend":"reference","seed":DEFAULT_SEED}]);
    d
}

pub(super) fn comparison() -> Value {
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

fn validate_label(label: &str) -> Result<(), Fault> {
    if label.is_empty()
        || label.len() > 80
        || !label
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_.:/-".contains(&c))
    {
        return Err("model must be a label of up to 80 ASCII letters, digits or _ . : / -".into());
    }
    Ok(())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
    suite: String,
    seed: u32,
    model: String,
    answers: Value,
}

// Each task earns one point for a complete, correct answer. Copy only
// expected numeric fields into the replay record, never free-form text.
fn grade(cases: &[Case], record: &Record) -> Result<Value, Fault> {
    if record.suite != VERSION {
        return Err("unsupported benchmark suite".into());
    }
    validate_label(&record.model)?;
    let answers = record
        .answers
        .as_object()
        .ok_or("answers must be an object")?;
    let mut retained = json!({});
    let mut scores = Vec::new();
    let mut passed = 0;
    for case in cases {
        let answer = answers.get(case.id);
        let mut normalized = json!({});
        let mut wrong = Vec::new();
        for (name, value) in case.answers.as_object().unwrap() {
            let candidate = answer.and_then(|a| a.get(name)).filter(|v| v.is_number());
            if let Some(given) = candidate {
                normalized[name] = given.clone();
            }
            let correct = candidate.and_then(Value::as_f64).is_some_and(|x| {
                let tol = if value.is_u64() { 0. } else { TOLERANCE };
                (x - value.as_f64().unwrap()).abs() <= tol
            });
            if !correct {
                wrong.push(name);
            }
        }
        if wrong.is_empty() {
            passed += 1;
        }
        if normalized != json!({}) {
            retained[case.id] = normalized;
        }
        scores.push(
            json!({"id":case.id,"tool":case.tool,"pass":wrong.is_empty(),
            "missingOrIncorrect":wrong,"expected":case.answers}),
        );
    }
    Ok(
        json!({"model":record.model,"passed":passed,"total":cases.len(),
        "scorePercent":100.*passed as f64/cases.len() as f64,"cases":scores,
        "record":{"suite":VERSION,"seed":record.seed,"model":record.model,"answers":retained}}),
    )
}

pub(super) fn run(args: Value) -> Result<Value, Fault> {
    let seed = args
        .get("seed")
        .map(|v| serde_json::from_value(v.clone()))
        .transpose()?
        .unwrap_or(DEFAULT_SEED);
    let backend = args["backend"].as_str().unwrap_or("reference");
    if backend != "submitted" && args.get("answers").is_some() {
        return Err("only submitted mode accepts answers".into());
    }
    let cases = suite::build(seed)?;
    let tasks = json!({"suite":VERSION,"seed":seed,"task":TASK,"cases":cases.iter().map(Case::public).collect::<Vec<_>>()});
    let mut elapsed = None;
    let (model, answers) = match backend {
        "reference" | "challenges" => {
            if args.get("model").is_some() {
                return Err("model is only valid for worker or submitted mode".into());
            }
            if backend == "challenges" {
                return Ok(tasks);
            }
            let mut solutions = json!({});
            for case in &cases {
                solutions[case.id] = case.answers.clone();
            }
            ("feta-reference", solutions)
        }
        "submitted" | "worker" => {
            let label = args["model"]
                .as_str()
                .ok_or("worker and submitted modes require a model label")?;
            validate_label(label)?;
            if label == "feta-reference" {
                return Err("reserved model label".into());
            }
            let values = if backend == "worker" {
                let start = Instant::now();
                let mut reply = worker(
                    &mut Session::default(),
                    "review",
                    TASK,
                    json!({"kind":"benchmark","model":label,"challenges":tasks}),
                )?;
                elapsed = Some(start.elapsed().as_millis() as u64);
                reply["answers"].take()
            } else {
                args["answers"].clone()
            };
            (label, values)
        }
        _ => return Err("unknown benchmark backend".into()),
    };
    let mut result = grade(
        &cases,
        &Record {
            suite: VERSION.into(),
            seed,
            model: model.into(),
            answers,
        },
    )?;
    result["backend"] = json!(backend);
    result["challenges"] = tasks;
    if let Some(ms) = elapsed {
        result["workerElapsedMs"] = json!(ms);
    }
    Ok(result)
}

#[derive(Default)]
struct Summary {
    scores: Vec<f64>,
    counts: BTreeMap<String, u64>,
}

pub(super) fn compare(mut args: Value) -> Result<Value, Fault> {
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
