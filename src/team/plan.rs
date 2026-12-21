use feta::{model, operations::Fault};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Plan {
    pub name: String,
    pub frame: String,
    pub jobs: Vec<Job>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Job {
    pub id: String,
    pub brief: String,
}

fn valid_id(id: &str) -> bool {
    let b = id.as_bytes();
    !b.is_empty()
        && b.len() <= 32
        && b[0].is_ascii_lowercase()
        && b.iter()
            .all(|v| v.is_ascii_lowercase() || v.is_ascii_digit() || *v == b'-')
}

// Studio creates a directory per worker. Keep new projects portable without
// changing which job IDs existing team manifests can load.
pub(crate) fn portable_id(id: &str) -> bool {
    valid_id(id)
        && !matches!(id, "aux" | "con" | "nul" | "prn")
        && !matches!(
            id.as_bytes(),
            [b'c', b'o', b'm', b'1'..=b'9'] | [b'l', b'p', b't', b'1'..=b'9']
        )
}

impl Plan {
    pub fn validate(&self) -> Result<(), Fault> {
        if !model::valid_name(&self.name) || self.frame.trim().is_empty() {
            return Err(
                "planner must name the model and specify its shared coordinate frame".into(),
            );
        }
        if !(2..=12).contains(&self.jobs.len()) {
            return Err("planner must assign 2–12 component jobs".into());
        }
        let mut seen = HashSet::new();
        for job in &self.jobs {
            if !valid_id(&job.id) {
                return Err(format!("invalid job ID {:?}; use a lowercase slug", job.id).into());
            }
            if !seen.insert(&job.id) || job.brief.trim().is_empty() {
                return Err(format!("each job needs a unique ID and a brief: {:?}", job.id).into());
            }
        }
        Ok(())
    }
}

pub(super) fn request(brief: &str, worker: &super::worker::Worker<'_>) -> Result<Plan, Fault> {
    let mut task = serde_json::json!({
        "role":"planner", "brief":brief,
        "instructions":"Plan a Feta 3D model as 2–12 independent geometry jobs with nonoverlapping ownership. Return JSON matching the example's field names and field types. Put all dimensions, units (metres), +Y-up orientation, origin, attachment coordinates and color palette in the frame string. Write each job brief as a string. Set precise locations so neighboring components meet. Feta supports axis-aligned boxes, ellipsoids and lofts with elliptical section rings, local radii and twist. For plates and panels use profile_extrusion and specify the plane, thickness, tolerance and positions of through holes or slots. Each job fits 512 parts. The entire assembly fits one million vertices. IDs start with a lowercase letter and contain only lowercase letters, digits and hyphens (maximum 32 bytes).",
        "response_example":{"name":"Desk lamp","frame":"Metres; +Y up; base centered at origin. Stem socket at [0,0.04,0], shade center at [0.12,0.30,0]. Teal #176566, alloy #B6AF91.","jobs":[
            {"id":"support","brief":"Base and arm ending at the shared shade center."},
            {"id":"shade","brief":"Shade and bulb centered on the arm tip."}]}
    });
    for attempt in 0..2 {
        let response = worker.call(&task).map_err(|e| format!("planner: {e}"))?;
        let parsed = serde_json::from_value::<Plan>(response.clone())
            .map_err(Fault::from)
            .and_then(|plan| {
                plan.validate()?;
                Ok(plan)
            });
        match parsed {
            Ok(plan) => return Ok(plan),
            Err(e) if attempt == 0 => {
                task["correction"] = serde_json::json!({"error":e.message,"previous":response});
            }
            Err(e) => return Err(format!("invalid team plan: {}", e.message).into()),
        }
    }
    unreachable!()
}
