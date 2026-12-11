mod studio;
mod team;
use feta::{
    model::Scene,
    operations::{self, Fault},
    protocol,
    session::Session,
};
use serde_json::{json, Value};
use std::{
    env,
    fs::File,
    io::{self, Read, Write},
};

const LIMIT: u64 = 8 << 20;
const USAGE: &str = "feta studio BRIEF -o NEW_DIR [--reference IMAGE]... [--style IMAGE] [--blender PATH] | team BRIEF -o NEW_DIR [-- WORKER ARG...] | assemble TEAM_DIR -o FILE.glb|FILE.png | build SCENE.json -o MODEL.glb | inspect SCENE.json | preview SCENE.json -o VIEW.png | schema | serve | mcp | version";

fn read_scene(path: &str) -> Result<Session, Fault> {
    let mut data = Vec::new();
    File::open(path)?.take(LIMIT + 1).read_to_end(&mut data)?;
    if data.len() as u64 > LIMIT {
        return Err("scene exceeds 8 MiB".into());
    }
    let scene: Scene = serde_json::from_slice(&data)?;
    let mut s = Session::default();
    s.load(scene)?;
    Ok(s)
}

fn run(args: &[String]) -> Result<(), Fault> {
    let result: Value = match args {
        [cmd] if cmd == "serve" || cmd == "mcp" => return Ok(protocol::serve(cmd == "mcp")?),
        [cmd] if cmd == "schema" => protocol::schema(),
        [cmd] if cmd == "version" || cmd == "--version" => {
            json!({"name":"feta","version":env!("CARGO_PKG_VERSION")})
        }
        [cmd] if ["help", "-h", "--help"].contains(&cmd.as_str()) => {
            writeln!(io::stdout().lock(), "{USAGE}")?;
            return Ok(());
        }
        [cmd, options @ ..] if cmd == "studio" => studio::run(options)?,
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
        [cmd, path] if cmd == "inspect" => read_scene(path)?.inspect(None)?,
        [cmd, path, flag, output] if flag == "-o" && cmd == "build" => {
            operations::export(&read_scene(path)?, output)?
        }
        [cmd, path, flag, output] if flag == "-o" && cmd == "preview" => {
            operations::save_preview(&read_scene(path)?, output)?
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
