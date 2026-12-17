//! File-based access to the same planning, memory and scale checks as MCP.
use crate::versioning::files::input;
use feta::{
    operations::{self, Fault},
    protocol::parse_unique,
};
use serde_json::{json, Map, Value};
use std::{
    collections::HashSet,
    io::{self, Write},
    path::Path,
    slice::Iter,
};

const PLAN: &str = r#"feta plan "BRIEF" [--scene SCENE.json] [--args OPTIONS.json]

Print a design plan with an executable workflow. OPTIONS supplies additional
plan_design arguments such as requirements and domains. Omit brief there."#;
const WORKFLOW: &str = r#"feta workflow PLAN.json [--scene SCENE.json] [--inputs INPUTS.json]

Read a plan from feta plan or its workflow object. INPUTS maps step IDs to tool
arguments. Check the report on stdout even when the exit status is nonzero."#;
const MEMORY: &str = r#"feta memory save ARGS.json [--scene SCENE.json]
feta memory resume PROJECT [--revision N] [--include-scene]
feta memory list [--limit N] [--offset N]

ARGS contains save_project arguments. Supply project and brief on creation,
then ifProjectRevision on updates. Use --scene to save the model as well.
Resume prints a project to stdout. See docs/project-memory.md."#;
const UNITS: &str = r#"feta units SCENE.json [--unit mm|cm|m|in] [--part NAME]
                      [--expected X Y Z [--tolerance LENGTH]]

Measure the bounding box of the scene or one part. --unit sets output and
expectation units (default mm). A mismatch exits nonzero with a JSON report."#;

fn object(path: &str) -> Result<Map<String, Value>, Fault> {
    let Value::Object(fields) = parse_unique(&input(path)?)? else {
        return Err(format!("expected a JSON object in {path:?}").into());
    };
    Ok(fields)
}

fn argument<'a>(args: &mut Iter<'a, String>, name: &str) -> Result<&'a str, Fault> {
    args.next()
        .map(String::as_str)
        .filter(|s| !s.starts_with('-') && !s.trim().is_empty())
        .ok_or_else(|| format!("expected a value for {name}").into())
}

fn number(args: &mut Iter<'_, String>, name: &str) -> Result<f64, Fault> {
    argument(args, name)?
        .parse::<f64>()
        .ok()
        .filter(|n| n.is_finite())
        .ok_or_else(|| format!("{name} expects a finite number").into())
}

fn execute(cmd: &str, args: &[String]) -> Result<Value, Fault> {
    let mut args = args.iter();
    let mut scene = None;
    let mut fields = Map::new();
    let op = match cmd {
        "plan" => {
            fields.insert("brief".into(), json!(argument(&mut args, "brief")?));
            "plan_design"
        }
        "workflow" => {
            let mut plan = object(argument(&mut args, "plan")?)?;
            let workflow = plan.remove("workflow").unwrap_or(Value::Object(plan));
            fields.insert("workflow".into(), workflow);
            "run_workflow"
        }
        "units" => {
            scene = Some(argument(&mut args, "scene")?);
            "check_scale"
        }
        "memory" => match argument(&mut args, "memory action")? {
            "save" => {
                fields = object(argument(&mut args, "save_project arguments")?)?;
                "save_project"
            }
            "resume" => {
                fields.insert("project".into(), json!(argument(&mut args, "project")?));
                "resume_project"
            }
            "list" => "list_projects",
            _ => return Err(MEMORY.into()),
        },
        _ => unreachable!(),
    };
    let mut flags = HashSet::new();
    while let Some(flag) = args.next() {
        if !flags.insert(flag) {
            return Err(format!("duplicate option {flag}").into());
        }
        let (field, value) = match (op, flag.as_str()) {
            ("plan_design" | "run_workflow" | "save_project", "--scene") => {
                scene = Some(argument(&mut args, flag)?);
                if op == "save_project" {
                    if fields.get("includeScene").is_some_and(|v| v != true) {
                        return Err("--scene requires includeScene to be true or omitted".into());
                    }
                    fields.insert("includeScene".into(), json!(true));
                }
                continue;
            }
            ("plan_design", "--args") => {
                let extra = object(argument(&mut args, flag)?)?;
                if extra.contains_key("brief") {
                    return Err("supply brief only on the command line".into());
                }
                fields.extend(extra);
                continue;
            }
            ("run_workflow", "--inputs") => {
                ("inputs", Value::Object(object(argument(&mut args, flag)?)?))
            }
            ("resume_project", "--include-scene") => ("includeScene", json!(true)),
            ("list_projects", "--limit" | "--offset") | ("resume_project", "--revision") => {
                let n = argument(&mut args, flag)?
                    .parse::<u64>()
                    .map_err(|_| format!("{flag} expects a nonnegative integer"))?;
                let key = if flag == "--revision" {
                    "projectRevision"
                } else {
                    &flag[2..]
                };
                (key, json!(n))
            }
            ("check_scale", "--unit" | "--part") => (&flag[2..], json!(argument(&mut args, flag)?)),
            ("check_scale", "--tolerance") => ("tolerance", json!(number(&mut args, flag)?)),
            ("check_scale", "--expected") => (
                "expectedSize",
                json!([
                    number(&mut args, flag)?,
                    number(&mut args, flag)?,
                    number(&mut args, flag)?
                ]),
            ),
            _ => {
                return Err(
                    format!("unexpected argument {flag:?} for {op}. See feta {cmd} --help").into(),
                )
            }
        };
        fields.insert(field.into(), value);
    }
    let mut session = scene
        .map(|s| operations::read_scene(Path::new(s)))
        .transpose()?
        .unwrap_or_default();
    operations::run(&mut session, op, Value::Object(fields))
}

pub fn run(cmd: &str, args: &[String]) -> Result<(), Fault> {
    let result = if args == ["--help"] || args == ["-h"] || (cmd == "memory" && args.is_empty()) {
        let help = match cmd {
            "plan" => PLAN,
            "workflow" => WORKFLOW,
            "memory" => MEMORY,
            "units" => UNITS,
            _ => unreachable!(),
        };
        json!({"usage":help})
    } else {
        execute(cmd, args)?
    };
    let mut out = io::stdout().lock();
    serde_json::to_writer(&mut out, &result)?;
    writeln!(out)?;
    match cmd {
        "workflow" if matches!(result["status"].as_str(), Some("failed" | "needs_input")) => {
            Err("workflow incomplete; see report on stdout".into())
        }
        "units" if result["pass"] == false => Err("scale mismatch; see report on stdout".into()),
        _ => Ok(()),
    }
}
