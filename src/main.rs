mod agent;
mod agent_config;
mod delivery_cli;
mod engineering_cli;
mod guide;
mod live;
mod looks_cli;
mod mechanical_cli;
mod motion_cli;
mod native_cli;
mod photo_cli;
mod printing_cli;
mod realism_cli;
mod reverse_cli;
mod reverse_input;
mod studio;
mod task_cli;
mod team;
mod tools_cli;
mod versioning;
mod video_cli;
mod visual_cli;
use feta::{
    cad, lod,
    operations::{self, Fault},
    protocol, simplify,
};
use serde_json::{json, Value};
use std::{
    env,
    io::{self, Write},
    path::Path,
};

const USAGE: &str = "feta guide MODEL PLAN.json -o NEW_DIR (guide --help for illustrated assembly instructions) | feta video SCENE.json|MODEL.glb -o NEW.mp4 (video --help for storyboards) | feta assembly (mates and exploded views) | feta visualize SCENE.json -o NEW.html | feta disassemble SCENE.json [-o NEW_DIR] [--plan RULES.json] | feta electronics (PCB design and KiCad) | feta tolerance (fits, stacks and compensation) | feta wiring (connectors, harness routing, pinouts and cut lists) | feta print (3D print, slice and G-code review help) | feta cad (sketch constraints, feature history, precision STEP, IGES and import help) | feta engineer DESIGN.json PLAN.json -o NEW_DIR | feta reverse MODEL.glb|MODEL.obj|MODEL.stl|MODEL.3mf|MODEL.step|MODEL.iges [--split] [--tolerance-mm N] -o NEW_DIR | feta understand MODEL.glb|SOURCE.json [--split] [--analysis-only] -o NEW_DIR | feta motion (parameters, joints, tests and animation help) | feta history (model versioning help) | feta live PROJECT [--swarm [--movie NEW.mp4] | --json | pause | resume | cancel | redirect TEXT] | feta ideas BRIEF [-o NEW_DIR] [--count 2..4] [--agent codex|claude | --agent-command PATH] | feta studio BRIEF -o NEW_DIR [--agent codex|claude | --agent-command PATH] [--model NAME] [--live [--swarm]] [--mode sketch|studio|professional|masterpiece] [--parallel 2..4] [--reference IMAGE]... [--style IMAGE] [--research | --blender PATH] | lod SCENE.json --triangles N --bytes N [--levels 1..4] [--bake-size N] [--audit PLAN.json] -o DIR | optimize MODEL.glb [--meshopt [--keep-positions NAME]...] -o NEW.glb | simplify SCENE.json --chord-mm NUMBER [--keep NAME]... -o NEW.json | audit MODEL.glb PLAN.json | render MODEL.glb -o DIR [--camera FILE] [--transparent | --background COLOR] | render MODEL.glb [--studio] [--transparent [--keep-shadow] | --background COLOR] [--photoreal | --gpu | --interactive] [--4k | --size WxH] [-o IMAGE.png] (render --help for options) | project SCENE.json PLAN.json -o RESULT.json | team BRIEF -o NEW_DIR [--agent codex|claude] [--model NAME] [-- WORKER ARG...] | assemble TEAM_DIR -o MODEL.ext | looks MODEL.glb [--select NAME -o NEW.glb | --gallery -o NEW.html] | build SCENE.json [--looks PLAN.json] [--standard] -o MODEL.ext (build --help for formats) | batch SCENE.json --formats glb,step,3mf -o NEW_DIR | draw SCENE.json [--view VIEW] [--section-mm N] -o NEW.svg|NEW.pdf|NEW.dxf | manufacture SCENE.json [--wall-mm N] [--overhang-deg N] [--repair NEW.json] | inspect SCENE.json | visual-review SCENE.json [-o NEW.png] (visual-review --help for options) | preview SCENE.json -o VIEW.png [--4k | --size PIXELS] [--transparent | --background COLOR] [--studio] | schema | feta plan BRIEF | feta workflow PLAN.json | feta memory save|resume|list | feta units SCENE.json | feta tools [QUERY...] (search agent tools, --help for options) | serve | mcp [--compact|--discover] | mcp config CLIENT [--compact|--discover] | check-update | version";

const BUILD_HELP: &str = r#"feta build SCENE.json -o MODEL.ext
feta build SCENE.json --standard -o MODEL.glb
feta build SCENE.json --looks PLAN.json [--standard] -o NEW.glb
feta looks MODEL.glb [--select NAME -o NEW.glb | --gallery -o NEW.html] (named material variants)

The output extension selects the format.
  .glb         Packed GLB with materials by default, --standard for core glTF 2.0
  .json        Editable scene
  .step, .stp  Faceted STEP in millimetres
  .obj         Wavefront OBJ in metres
  .stl         Binary STL in millimetres
  .3mf         Printable assembly with base colours, Z up, millimetres
  .ply         Binary PLY with vertex colours, metres
  .usdz        Static USD package, metres
  .fbx         Static ASCII FBX 7.4, centimetres
  .iges, .igs  IGES triangle surfaces in millimetres
  .dxf         Front projection at 1:1 in millimetres
  .pdf, .svg   Dimensioned drawing sheet
See cad --help for precision solids, draw --help for sections, batch --help for multiple files."#;

fn run(args: &[String]) -> Result<(), Fault> {
    if matches!(args.first().map(String::as_str), Some("mcp" | "serve")) {
        operations::register_cli()?;
    }
    let result: Value = match args {
        [cmd, opts @ ..] if cmd == "guide" => guide::run(opts)?,
        [cmd, opts @ ..] if cmd == "visualize" => operations::visualize_cli(opts)?,
        [cmd, opts @ ..] if matches!(cmd.as_str(), "disassemble" | "explode") => {
            operations::disassemble_cli(opts)?
        }
        [cmd, sub, opts @ ..]
            if cmd == "assembly" && matches!(sub.as_str(), "disassemble" | "explode") =>
        {
            operations::disassemble_cli(opts)?
        }
        [cmd, opts @ ..] if cmd == "wire" => engineering_cli::run("wiring", opts)?,
        [cmd, opts @ ..]
            if matches!(
                cmd.as_str(),
                "assembly" | "electronics" | "tolerance" | "wiring"
            ) =>
        {
            engineering_cli::run(cmd, opts)?
        }
        [cmd, opts @ ..] if cmd == "print" => printing_cli::run(opts)?,
        [cmd, opts @ ..] if cmd == "cad" => cad::run(opts)?,
        [cmd, opts @ ..] if cmd == "engineer" => cad::engineer_cli(opts)?,
        [cmd, flag] if cmd == "check-update" && flag == "--hook" => {
            let report = feta::updates::check();
            if report["status"] == "disabled" {
                json!({})
            } else {
                let info = feta::updates::summary(&report);
                let mut hook = json!({"hookSpecificOutput":{"hookEventName":"SessionStart","additionalContext":info}});
                if report["update_available"] == true {
                    hook["systemMessage"] = json!(info);
                }
                hook
            }
        }
        [cmd] if cmd == "check-update" => feta::updates::check(),
        [cmd, sub, args @ ..] if cmd == "mcp" && sub == "config" => agent_config::run(args)?,
        [cmd, flag] if cmd == "mcp" && flag == "--discover" => {
            return Ok(protocol::serve_discovery()?)
        }
        [cmd, flag] if cmd == "mcp" && flag == "--compact" => return Ok(protocol::serve_compact()?),
        [cmd, flag] if cmd == "mcp" && matches!(flag.as_str(), "-h" | "--help") => {
            json!({"usage":"feta mcp [--compact|--discover] | feta mcp config CLIENT [--compact|--discover]","help":"Use --compact for smaller schemas or --discover for four entry points and on-demand schemas. Run feta mcp config for available clients. See docs/agent-interfaces.md."})
        }
        [cmd] if cmd == "serve" || cmd == "mcp" => return Ok(protocol::serve(cmd == "mcp")?),
        [cmd, options @ ..] if cmd == "draw" || cmd == "batch" => delivery_cli::run(cmd, options)?,
        [cmd, options @ ..] if cmd == "manufacture" => feta::manufacture::run(options)?,
        [cmd, options @ ..] if cmd == "reverse" => reverse_cli::run(options)?,
        [cmd, options @ ..] if cmd == "understand" => mechanical_cli::analyze(options)?,
        [cmd, options @ ..] if motion_cli::COMMANDS.contains(&cmd.as_str()) => {
            motion_cli::run(cmd, options)?
        }
        [cmd, options @ ..] if versioning::COMMANDS.contains(&cmd.as_str()) => {
            versioning::run(cmd, options)?
        }
        [cmd, opts @ ..] if cmd == "tools" => tools_cli::run(opts)?,
        [cmd, opts @ ..] if matches!(cmd.as_str(), "plan" | "workflow" | "memory" | "units") => {
            return task_cli::run(cmd, opts)
        }
        [cmd] if cmd == "schema" => protocol::schema(),
        [cmd] if cmd == "version" || cmd == "--version" => {
            json!({"name":"feta","version":env!("CARGO_PKG_VERSION")})
        }
        [cmd] if ["help", "-h", "--help"].contains(&cmd.as_str()) => {
            writeln!(io::stdout().lock(), "{USAGE}")?;
            return Ok(());
        }
        [cmd, flag] if cmd == "build" && ["--help", "-h"].contains(&flag.as_str()) => {
            writeln!(io::stdout().lock(), "{BUILD_HELP}")?;
            return Ok(());
        }
        [cmd, model, plan] if cmd == "audit" => {
            let report = native_cli::audit(model, plan)?;
            serde_json::to_writer(io::stdout().lock(), &report)?;
            writeln!(io::stdout().lock())?;
            if !report.pass {
                return Err("model failed measurements; see audit on stdout".into());
            }
            return Ok(());
        }
        [cmd, options @ ..] if cmd == "render" && realism_cli::requested(options) => {
            video_cli::still(options)?
        }
        [cmd, options @ ..] if cmd == "render" => photo_cli::run(options)?,
        [cmd, options @ ..] if cmd == "video" => video_cli::run(options)?,
        [cmd, options @ ..] if cmd == "visual-review" => return visual_cli::run(options),
        [cmd, options @ ..] if cmd == "preview" => photo_cli::preview(options)?,
        [cmd, scene, plan, flag, output] if cmd == "project" && flag == "-o" => {
            native_cli::project(scene, plan, output)?
        }
        [cmd, options @ ..] if cmd == "lod" => lod::run(options)?,
        [cmd, options @ ..] if cmd == "optimize" => feta::optimize::run(options)?,
        [cmd, options @ ..] if cmd == "simplify" => simplify::run(options)?,
        [cmd, options @ ..] if cmd == "live" => live::run(options)?,
        [cmd, flag] if cmd == "studio" && ["--help", "-h"].contains(&flag.as_str()) => {
            writeln!(
                io::stdout().lock(),
                "{}\n\n{}",
                studio::quality::help(),
                live::HELP
            )?;
            return Ok(());
        }
        [cmd, options @ ..] if matches!(cmd.as_str(), "ideas" | "/ideas" | "*/ideas") => {
            studio::ideas::run(options)?
        }
        [cmd, options @ ..] if cmd == "studio" => live::start(options)?,
        [cmd, options @ ..] if cmd == "team" => team::cli(options)?,
        [cmd, project, flag, output] if cmd == "assemble" && flag == "-o" => {
            team::assemble(project, output)?
        }
        [cmd, path] if cmd == "inspect" => {
            operations::read_scene(Path::new(path))?.inspect(None)?
        }
        [cmd, opts @ ..] if cmd == "build" => looks_cli::build(opts)?,
        [cmd, opts @ ..] if cmd == "looks" => looks_cli::run(opts)?,
        _ => return Err(USAGE.into()),
    };
    let mut out = io::stdout().lock();
    serde_json::to_writer(&mut out, &result)?;
    writeln!(out)?;
    Ok(())
}

fn main() {
    if let Err(error) = run(&env::args().skip(1).collect::<Vec<_>>()) {
        let _ = writeln!(io::stderr().lock(), "{}", json!({"ok":false,"error":error}));
        std::process::exit(1);
    }
}
