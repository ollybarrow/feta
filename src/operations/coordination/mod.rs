//! Isolated engineering reviews and reproducible, independently scored trials.
//! Worker output is evidence. It is never interpreted as a tool invocation.
mod benchmark;
mod suite;
mod team;

use super::{tool, Fault};
use crate::{operations, session::Session};
use serde_json::{json, Value};

pub(super) fn descriptors() -> Vec<Value> {
    vec![
        team::descriptor(),
        benchmark::descriptor(),
        benchmark::comparison(),
    ]
}

pub(super) fn run(s: &Session, op: &str, args: Value) -> Result<Value, Fault> {
    match op {
        "run_engineering_team" => team::run(s, args),
        "benchmark_agent" => benchmark::run(args),
        "compare_benchmarks" => benchmark::compare(args),
        _ => Err("unknown coordination tool".into()),
    }
}

// Keep the worker transport, output cap, trust boundary and timeout in one
// place. A benchmark always passes an empty session here to avoid sending
// the user's inspection with an unrelated problem set.
fn worker(s: &mut Session, role: &str, task: &str, input: Value) -> Result<Value, Fault> {
    let mut result = operations::run(
        s,
        "spawn_specialist",
        json!({
            "role":role,"task":task,"backend":"worker","input":input
        }),
    )?;
    Ok(result["report"].take())
}
