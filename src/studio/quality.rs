//! Opt-in generation policies. Plain Studio runs retain their historical limits.
mod candidate;
mod competition;
mod judge;

use super::{produce_at, run_once, save, survey, Options, Task};
use candidate::Candidate;
use feta::operations::Fault;
use serde_json::{json, Value};
use std::fs;

#[derive(Default, Clone)]
pub(super) struct Settings {
    pub mode: Option<String>,
    pub calls: Option<usize>,
    pub seconds: Option<u64>,
    pub lanes: Option<usize>,
    pub seeded: bool,
    pub directives: String,
}

pub(crate) fn help() -> &'static str {
    r#"feta studio BRIEF -o NEW_DIR [--reference IMAGE]... [--style IMAGE]
    [--agent codex|claude | --agent-command PATH] [--model NAME]
    [--research | --blender PATH] [--parallel 2..4]
    [--mode sketch|studio|professional|masterpiece]
    [--max-calls N] [--max-seconds N] [--lanes N]

Choose Codex (default), Claude Code or a local Studio adapter. Agents receive the brief, references and relevant renders.
Plain Studio retains its original review loop. Explicit modes set shared upper limits.

  sketch        Draft and visual review, one round. 5 calls, 600 seconds.
  studio        Author, finish, review and repair. 18 calls, 1800 seconds.
  professional  Compare independently approved designs. 3 lanes, 36 calls, 3600 seconds.
  masterpiece   Refine the best and try fresh alternatives. 4 lanes, 120 calls,
                10800 seconds. Stop after two waves without a material improvement.

Native modes share one dimensional survey. --research permits the surveyor to search.
--blender uses visual review only and cannot be combined with --parallel.
--parallel N assigns N separate modelers to each fresh design. Sketch adds N-1
calls to its default cap and Studio uses max(18, 13 + 3*N).
--lanes sets simultaneous designs, up to four lanes and eight modelers total.
One lane evaluates competing designs sequentially in the two comparison modes.
Every agent invocation, including retries and judges, counts toward --max-calls.
Time includes pauses. The best current approval survives a budget stop.
See status.json for the winning project and candidates/ for alternatives."#
}

pub(super) fn annotate(opts: &Options, status: &mut Value) {
    status["agent"] = json!(opts.agent.name());
    if let Some(model) = &opts.agent.model {
        status["agent_model"] = json!(model);
    }
    if let Some(mode) = &opts.quality.mode {
        status["mode"] = json!(mode);
        status["calls"] = json!(opts.control.calls());
        status["max_calls"] = json!(opts.quality.calls);
        status["max_seconds"] = json!(opts.quality.seconds);
        status["lanes"] = json!(opts.quality.lanes);
    }
}

fn configure(opts: &mut Options) -> Result<bool, Fault> {
    let artists = opts.parallel.unwrap_or(1);
    let settings = &mut opts.quality;
    let (calls, seconds, lanes) = match settings.mode.as_deref() {
        None if settings.calls.is_none()
            && settings.seconds.is_none()
            && settings.lanes.is_none() =>
        {
            return Ok(false)
        }
        Some("sketch") => {
            opts.rounds = 1;
            settings.directives = "This is a single-pass sketch. Prioritize accurate proportions, a readable silhouette, physical connections and defining features. Deliver a buildable scene and REBUILD.md on this pass.".into();
            (4 + artists, 600, 1)
        }
        Some("studio") => (18.max(13 + 3 * artists), 1800, 1),
        Some("professional") => (36, 3600, 3),
        Some("masterpiece") => (120, 10800, 4),
        _ => return Err("choose a --mode before setting generation limits".into()),
    };
    let multi = lanes > 1;
    let cap = if multi { 4.min(8 / artists) } else { 1 };
    let width = *settings.lanes.get_or_insert(lanes.min(cap));
    if !(1..=cap).contains(&width) {
        return Err(format!(
            "--lanes must be between 1 and {cap} with this mode and modeler count"
        )
        .into());
    }
    let calls = *settings.calls.get_or_insert(calls);
    let seconds = *settings.seconds.get_or_insert(seconds);
    if calls == usize::MAX {
        return Err("--max-calls exceeds the supported range".into());
    }
    if std::time::Instant::now()
        .checked_add(std::time::Duration::from_secs(seconds))
        .is_none()
    {
        return Err("--max-seconds exceeds the supported range".into());
    }
    opts.control.limit(calls, seconds);
    Ok(multi)
}

pub(super) fn run(mut opts: Options) -> Result<Value, Fault> {
    if !configure(&mut opts)? {
        return run_once(opts);
    }
    let root = super::reserve(&opts)?;
    opts.control.open(&root)?;
    let mut history = competition::History::default();
    let result = (|| {
        opts.snapshot_inputs(&root)?;
        survey::prepare(&mut opts, &root)?;
        fs::create_dir(root.join("candidates"))?;
        fs::create_dir(root.join("comparisons"))?;
        history.run(&opts, &root)
    })();
    if let Err(error) = &result {
        let _ = opts.control.close();
        for name in ["model.glb", "preview.png"] {
            let _ = fs::remove_file(root.join(name));
        }
        let mut status = history.status(&opts, &root, "failed");
        status["code"] = json!(error.code);
        status["error"] = json!(error.message);
        let _ = save(&root.join("status.json"), &status);
    }
    result
}
