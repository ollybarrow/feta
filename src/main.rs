mod live;
mod lod;
mod mechanical_cli;
mod motion_cli;
mod native_cli;
mod photo_cli;
mod reverse_cli;
mod reverse_input;
mod simplify;
mod studio;
mod team;
mod versioning;
use feta::{
    operations::{self, Fault},
    protocol,
};
use serde_json::{json, Value};
use std::{
    env,
    io::{self, Write},
    path::Path,
};

const USAGE: &str = "feta reverse MODEL.glb|MODEL.obj|MODEL.stl [--split] [--tolerance-mm N] -o NEW_DIR | feta understand MODEL.glb|SOURCE.json [--split] [--analysis-only] -o NEW_DIR | feta motion (parameters, joints, tests and animation help) | feta history (model versioning help) | feta live PROJECT [--swarm [--movie NEW.mp4] | --json | pause | resume | cancel | redirect TEXT] | feta studio BRIEF -o NEW_DIR [--live [--swarm]] [--mode sketch|studio|professional|masterpiece] [--parallel 2..4] [--reference IMAGE]... [--style IMAGE] [--research | --blender PATH] | lod SCENE.json --triangles N --bytes N [--levels 1..4] [--bake-size N] [--audit PLAN.json] -o DIR | optimize MODEL.glb [--meshopt [--keep-positions NAME]...] -o NEW.glb | simplify SCENE.json --chord-mm NUMBER [--keep NAME]... -o NEW.json | audit MODEL.glb PLAN.json | render MODEL.glb -o DIR [--camera FILE] | render MODEL.glb --studio [--photoreal --4k | --gpu | --interactive] [-o IMAGE.png] (render --help for options) | project SCENE.json PLAN.json -o RESULT.json | team BRIEF -o NEW_DIR [-- WORKER ARG...] | assemble TEAM_DIR -o FILE.glb|FILE.png|FILE.step|FILE.stp|FILE.obj|FILE.stl | build SCENE.json -o MODEL.glb|MODEL.json|MODEL.step|MODEL.stp|MODEL.obj|MODEL.stl | build SCENE.json --standard -o MODEL.glb | inspect SCENE.json | preview SCENE.json -o VIEW.png | schema | serve | mcp | version";

const BUILD_HELP: &str = r#"feta build SCENE.json -o MODEL.ext
feta build SCENE.json --standard -o MODEL.glb

The output extension selects the format.
  .glb         Packed GLB with materials by default, --standard for core glTF 2.0
  .json        Editable scene
  .step, .stp  Faceted STEP in millimetres
  .obj         Wavefront OBJ in metres
  .stl         Binary STL in millimetres
STEP, OBJ and STL keep the Y-up geometry and omit materials."#;

fn run(args: &[String]) -> Result<(), Fault> {
    let result: Value = match args {
        [cmd] if cmd == "serve" || cmd == "mcp" => return Ok(protocol::serve(cmd == "mcp")?),
        [cmd, options @ ..] if cmd == "reverse" => reverse_cli::run(options)?,
        [cmd, options @ ..] if cmd == "understand" => mechanical_cli::analyze(options)?,
        [cmd, options @ ..] if motion_cli::COMMANDS.contains(&cmd.as_str()) => {
            motion_cli::run(cmd, options)?
        }
        [cmd, options @ ..] if versioning::COMMANDS.contains(&cmd.as_str()) => {
            versioning::run(cmd, options)?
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
        [cmd, options @ ..] if cmd == "render" && photo_cli::single(options) => {
            photo_cli::run(options)?
        }
        [cmd, options @ ..] if cmd == "render" => native_cli::render(options)?,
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
        [cmd, options @ ..] if cmd == "studio" => live::start(options)?,
        [cmd, brief, flag, output] if cmd == "team" && flag == "-o" => {
            team::run(brief, output, &[])?
        }
        [cmd, brief, flag, output, separator, worker @ ..]
            if cmd == "team" && flag == "-o" && separator == "--" && !worker.is_empty() =>
        {
            team::run(brief, output, worker)?
        }
        [cmd, project, flag, output] if cmd == "assemble" && flag == "-o" => {
            team::assemble(project, output)?
        }
        [cmd, path] if cmd == "inspect" => {
            operations::read_scene(Path::new(path))?.inspect(None)?
        }
        [cmd, path, mode, flag, output]
            if cmd == "build" && mode == "--standard" && flag == "-o" =>
        {
            operations::export_standard(&operations::read_scene(Path::new(path))?, output)?
        }
        [cmd, path, flag, output] if flag == "-o" && cmd == "build" => {
            operations::export(&operations::read_scene(Path::new(path))?, output)?
        }
        [cmd, path, flag, output] if flag == "-o" && cmd == "preview" => {
            operations::save_preview(&operations::read_scene(Path::new(path))?, output)?
        }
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
