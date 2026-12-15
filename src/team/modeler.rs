use super::{
    assembly::{source_bytes, Assembly},
    plan::{Job, Plan},
    save_bytes,
    worker::Worker,
};
use feta::{model::Scene, operations::Fault, protocol, session::Session};
use serde::Serialize;
use serde_json::{json, Value};
use std::path::Path;

const MAX_ATTEMPTS: usize = 3;
const MODELER: &str = "You are a component modeler. Create only your assigned geometry in the shared world coordinates and palette. Return one JSON object matching the supplied Feta scene schema. Use concise unique local part names. Respect ownership of neighboring components. Output real geometry with positive dimensions, at least one part, and no prose.";
const REPAIR: &str = "Fix the reported validation error and return the complete corrected scene. Preserve valid parts, names, shared coordinates and interfaces with other jobs.";

#[derive(Serialize)]
pub(super) struct JobStatus {
    pub id: String,
    pub status: &'static str,
    pub attempts: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

fn bounded_error(mut message: String) -> String {
    const LIMIT: usize = 4096;
    if message.len() > LIMIT {
        let mut end = LIMIT;
        while !message.is_char_boundary(end) {
            end -= 1;
        }
        message.truncate(end);
        message.push_str("… (truncated)");
    }
    message
}

impl JobStatus {
    pub fn failed(job: &Job, attempts: usize, message: String) -> Self {
        Self {
            id: job.id.clone(),
            status: "failed",
            attempts,
            error: Some(bounded_error(message)),
        }
    }
}

fn validate(job: &Job, response: &Value) -> Result<(Vec<u8>, Session), Fault> {
    let scene: Scene = serde_json::from_value(response.clone())
        .map_err(|e| format!("worker {} returned an invalid scene: {e}", job.id))?;
    let bytes = source_bytes(&scene)?.ok_or("component scene exceeds 8 MiB")?;
    let session = Assembly::prepare(&job.id, scene)?;
    // Keep invalid geometry or artwork within this job's retry loop.
    feta::glb::packed(&session.meshes()).map_err(|e| format!("worker {}: {e}", job.id))?;
    Ok((bytes, session))
}

fn correct(task: &mut Value, error: String, previous: Value) {
    task["correction"] =
        json!({"instructions":REPAIR,"error":bounded_error(error),"previous":previous});
    // Leave room for the original job, plan, schema and instructions if the
    // previous response already uses nearly the entire protocol payload.
    if serde_json::to_vec(task).expect("JSON value").len() > protocol::MAX_INPUT {
        let correction = task["correction"]
            .as_object_mut()
            .expect("correction object");
        correction.remove("previous");
        correction.insert("previous_omitted".into(), Value::Bool(true));
    }
}

pub(super) fn run(
    worker: &Worker<'_>,
    brief: &str,
    plan: &Plan,
    job: &Job,
    jobs: &Path,
) -> (JobStatus, Option<Session>) {
    let mut task = json!({"role":"modeler","instructions":MODELER,"brief":brief,
        "job":job,"plan":plan,"schema":protocol::schema()});
    for attempt in 1..=MAX_ATTEMPTS {
        let bytes = match worker.call_raw(&task) {
            Ok(bytes) => bytes,
            Err(e) => return (JobStatus::failed(job, attempt, e), None),
        };
        let (error, previous) = match serde_json::from_slice(&bytes) {
            Ok(response) => match validate(job, &response) {
                Ok((source, session)) => {
                    if let Err(e) = save_bytes(&jobs.join(format!("{}.json", job.id)), &source) {
                        return (
                            JobStatus::failed(job, attempt, format!("saving component: {e}")),
                            None,
                        );
                    }
                    let status = JobStatus {
                        id: job.id.clone(),
                        status: "accepted",
                        attempts: attempt,
                        error: None,
                    };
                    return (status, Some(session));
                }
                Err(e) => (e.message, response),
            },
            Err(e) => (
                format!("worker returned invalid JSON: {e}"),
                Value::String(String::from_utf8_lossy(&bytes).into_owned()),
            ),
        };
        if attempt == MAX_ATTEMPTS {
            return (JobStatus::failed(job, attempt, error), None);
        }
        correct(&mut task, error, previous);
    }
    unreachable!()
}

#[test]
fn packing_failures_are_returned_to_the_responsible_worker() {
    let job = Job {
        id: "trim".into(),
        brief: "Label".into(),
    };
    let scene = json!({"version":1,"name":"Label","parts":[{
        "name":"mark","material":{"base_color_png":"YWJj"},
        "shape":{"type":"mesh","positions":[[0,0,0],[1,0,0],[0,1,0]],
        "texcoords":[[0,0],[1,0],[0,1]],"indices":[0,1,2]}
    }]});
    let Err(error) = validate(&job, &scene) else {
        panic!("accepted invalid texture");
    };
    assert!(error.message.contains("trim"));
    assert!(error.message.contains("invalid embedded PNG"));
}
