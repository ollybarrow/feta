use feta::{
    audit::Plan,
    model::valid_name,
    operations::{Fault, MAX_SCENE_BYTES},
    session::{MAX_PARTS, MAX_VERTICES},
};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub(super) fn instructions(count: usize) -> String {
    let mib = MAX_SCENE_BYTES >> 20;
    format!(
        r#"Use a single compact JSON object with "frame", "checks" and "team". Each check is one seven-element row [label,parts,metric,axis,target,tolerance,basis]. Examples: ["Pads","pad.*","count",null,2,0,"brief"], ["Contact","pad.*","min","y",0,0.001,"floor"]. Use null for the count axis. Keep every measurement and evidence field. Use concise labels and short factual bases. Include "team":{{"name":"model name","interfaces":"shared specification","jobs":[{{"id":"slug","brief":"assignment","weight":1}}]}}. Return only these three fields in one JSON object under 64 KiB. Keep the handoff concise. Aim for a single-line frame, one line per check, interfaces under 1800 characters and about 300 characters per job. All workers receive the whole brief, plan and shared interfaces. State each landmark once. Spend words on connections across jobs. Avoid restating the brief, describing implementation or specifying details internal to one job.

Assign exactly {count} independent geometry jobs. Give each a unique lowercase ID starting with a letter and using a–z, digits or hyphens, at most 32 characters. Balance actual modeling effort across jobs. The first owns the core assembly and the full model's camera and reference registration. Assign unique mesh names or disjoint prefixes that match the checks. Names survive assembly unchanged.

In interfaces specify shared world axes, numerical attachment points [x,y,z], mating dimensions, joint directions, clearances and a consistent palette of colors and materials. Name one owner for every joint, anchor and piece of trim. Keep dependent details together, including lettering with its host and mounted accessories with their brackets. Each brief must make the job buildable in isolation without gaps or duplicate geometry.

Set integer weights 1–10 proportional to expected geometric complexity. All jobs together share one scene of at most {MAX_PARTS} parts, {mib} MiB compact JSON and {MAX_VERTICES} vertices. Leave headroom for finishing. Favor economical geometry for repeated details."#
    )
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Survey {
    team: Team,
    #[serde(flatten)]
    measurements: Plan,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Team {
    pub(super) name: String,
    pub(super) interfaces: String,
    pub(super) jobs: Vec<Job>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Job {
    pub(super) id: String,
    pub(super) brief: String,
    #[serde(default = "default_weight")]
    pub(super) weight: usize,
}

fn default_weight() -> usize {
    1
}

#[derive(Serialize)]
pub(super) struct Budget {
    pub(super) parts: usize,
    pub(super) bytes: usize,
    pub(super) vertices: usize,
}

pub(super) fn parse(text: &str, count: usize) -> Result<(Plan, Team), Fault> {
    if text.len() > 65536 {
        return Err("parallel survey exceeds 64 KiB".into());
    }
    let Survey { measurements, team } = serde_json::from_str(text)?;
    // The audit CLI reads the pretty-printed copy, including the trailing newline.
    if serde_json::to_vec_pretty(&measurements)?.len() >= 65536 {
        return Err("saved measurements would exceed 64 KiB, shorten the plan".into());
    }
    if !valid_name(&team.name) || team.interfaces.trim().is_empty() {
        return Err("provide a valid model name and shared interfaces".into());
    }
    if team.jobs.len() != count {
        return Err(format!("team must assign exactly {count} jobs").into());
    }
    let mut seen = HashSet::new();
    for job in &team.jobs {
        if !crate::team::portable_id(&job.id) || !seen.insert(&job.id) {
            return Err(format!("invalid or duplicate job ID {:?}", job.id).into());
        }
        if job.brief.trim().is_empty() || !(1..=10).contains(&job.weight) {
            return Err(format!("job {} needs a brief and weight of 1–10", job.id).into());
        }
    }
    Ok((measurements, team))
}

impl Team {
    pub(super) fn budget(&self, index: usize) -> Budget {
        // Round cumulative boundaries so even indivisible limits are allocated exactly.
        let total: usize = self.jobs.iter().map(|job| job.weight).sum();
        let start: usize = self.jobs[..index].iter().map(|job| job.weight).sum();
        let end = start + self.jobs[index].weight;
        let share = |limit: usize| limit * end / total - limit * start / total;
        Budget {
            parts: share(MAX_PARTS),
            bytes: share(MAX_SCENE_BYTES as usize),
            vertices: share(MAX_VERTICES),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    fn survey() -> Value {
        json!({
            "frame":"Y up", "checks":[
                {"label":"Caps","parts":"cap.*","metric":"count","target":2,
                 "tolerance":0,"basis":"design"}
            ],
            "team":{"name":"Example","interfaces":"Caps meet body at X = ±0.1","jobs":[
                {"id":"body","brief":"Body and camera","weight":2},
                {"id":"caps","brief":"End caps"}
            ]}
        })
    }

    #[test]
    fn splits_a_single_response_and_allocates_the_full_scene() {
        let (plan, team) = parse(&survey().to_string(), 2).unwrap();
        let text = serde_json::to_string(&plan).unwrap();
        Plan::parse(&text).unwrap().validate_native().unwrap();
        assert_eq!(team.jobs[1].weight, 1);
        let (body, caps) = (team.budget(0), team.budget(1));
        assert_eq!(body.parts, MAX_PARTS * 2 / 3);
        assert_eq!(body.parts + caps.parts, MAX_PARTS);
        assert_eq!(body.bytes + caps.bytes, MAX_SCENE_BYTES as usize);
        assert_eq!(body.vertices + caps.vertices, MAX_VERTICES);
    }

    #[test]
    fn compact_survey_rows_pass_through_the_same_plan_validation() {
        let mut input = survey();
        input["checks"] = json!([
            ["Caps", "cap.*", "count", null, 2, 0, "design"],
            ["Width", "*", "span", "x", 1, 0.01, "design"],
            [
                "Ends",
                "cap.*",
                "center",
                "x",
                [-0.49, 0.49],
                0.01,
                "design"
            ]
        ]);
        let (plan, _) = parse(&input.to_string(), 2).unwrap();
        let output = serde_json::to_value(plan).unwrap();
        let (expanded, _) = parse(&survey().to_string(), 2).unwrap();
        assert_eq!(
            output["checks"][0],
            serde_json::to_value(expanded).unwrap()["checks"][0]
        );
        assert_eq!(output["checks"][1]["axis"], "x");
        assert_eq!(output["checks"][2]["target"], json!([-0.49, 0.49]));
        input["checks"][0][4] = json!(0);
        assert!(parse(&input.to_string(), 2).is_err());
    }

    #[test]
    fn saved_measurements_must_also_fit_the_audit_limit() {
        let mut input = survey();
        let mut check = input["checks"][0].clone();
        for i in 0..8 {
            check["label"] = json!(format!("Caps {i}"));
            input["checks"].as_array_mut().unwrap().push(check.clone());
        }
        input["frame"] = json!("x".repeat(65536 - input.to_string().len()));
        let text = input.to_string();
        assert!(text.len() < 65536);
        assert!(parse(&text, 2).is_err());
    }

    #[test]
    fn rejects_invalid_assignments_and_measurements() {
        assert!(parse(&survey().to_string(), 3).is_err());
        for (path, invalid) in [
            ("/frame", json!(" ")),
            ("/checks/0/target", json!(-1)),
            ("/team", Value::Null),
            ("/team/name", json!(" ")),
            ("/team/interfaces", json!("")),
            ("/team/jobs/1/id", json!("../body")),
            ("/team/jobs/1/id", json!("body")),
            ("/team/jobs/1/id", json!("aux")),
            ("/team/jobs/1/id", json!("com1")),
            ("/team/jobs/0/weight", json!(0)),
            ("/team/jobs/0/weight", json!(11)),
            ("/team/jobs/0/brief", json!(" ")),
        ] {
            let mut input = survey();
            *input.pointer_mut(path).unwrap() = invalid;
            assert!(parse(&input.to_string(), 2).is_err(), "{input}");
        }
        let mut input = survey();
        input["extra"] = json!(true);
        assert!(parse(&input.to_string(), 2).is_err());
    }
}
