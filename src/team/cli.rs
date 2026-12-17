use super::{json, run, Agent, Fault, Provider, Value, Worker};

const USAGE: &str = "feta team BRIEF -o NEW_DIR [--agent codex|claude] [--model MODEL]
feta team BRIEF -o NEW_DIR -- WORKER [ARG...]

Use --agent or FETA_AGENT to choose the planner and component modelers.
Codex is the default. A custom worker receives one JSON request on stdin
and returns its result on stdout. See docs/studio.md.";

pub fn cli(args: &[String]) -> Result<Value, Fault> {
    if args.is_empty() || args == ["--help"] || args == ["-h"] {
        return Ok(json!({"usage":USAGE}));
    }
    let (brief, mut rest) = args.split_first().ok_or(USAGE)?;
    let (mut output, mut agent, mut model) = (None, None, None);
    while let [flag, value, more @ ..] = rest {
        match flag.as_str() {
            "--" => {
                if agent.is_some() || model.is_some() {
                    return Err("choose a named agent or a custom team worker".into());
                }
                if value.is_empty() {
                    return Err(USAGE.into());
                }
                return run(
                    brief,
                    output.ok_or(USAGE)?,
                    &Worker::External {
                        program: value,
                        args: more,
                    },
                );
            }
            "-o" if output.is_none() => output = Some(value.as_str()),
            "--agent" if agent.is_none() => agent = Some(value.as_str()),
            "--model" if model.is_none() => model = Some(value.as_str()),
            _ => return Err(USAGE.into()),
        }
        rest = more;
    }
    if !rest.is_empty() {
        return Err(USAGE.into());
    }
    let output = output.ok_or(USAGE)?;
    let agent = Agent::resolve(agent, model, None)?;
    if agent.provider == Provider::Custom {
        return Err("use feta team BRIEF -o NEW_DIR -- WORKER [ARG...] for a custom worker".into());
    }
    run(brief, output, &Worker::Builtin(agent))
}
