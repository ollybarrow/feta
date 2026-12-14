use feta::{
    operations::{read_scene, Fault, MAX_SCENE_BYTES},
    protocol::parse_unique,
    session::Session,
    wiring,
};
use serde_json::{json, Value};
use std::{fs::File, io::Read, path::Path};

const HELP: &str = "feta wiring catalog
feta wiring check PLAN.json [--scene SOURCE.json]
feta wiring [build] PLAN.json [--scene SOURCE.json] -o NEW_DIR

Route a harness on its own or add it to a copy of a model.
Use millimetres, Y up and connector.pin endpoints. See docs/wiring.md.
Build writes scene.json, model.glb, preview.png, wiring.html, wiring.svg,
cut-list.csv, pinout.csv, bom.csv, report.json and the editable plan.";

pub fn run(args: &[String]) -> Result<Value, Fault> {
    if args.is_empty() || args == ["-h"] || args.last().is_some_and(|a| a == "--help") {
        return Ok(json!({"usage":HELP}));
    }
    if args == ["catalog"] {
        return Ok(wiring::catalog());
    }
    let (check, rest) = match args[0].as_str() {
        "check" => (true, &args[1..]),
        "build" => (false, &args[1..]),
        _ => (false, args),
    };
    let (input, mut flags) = rest.split_first().ok_or(HELP)?;
    let (mut source, mut dest) = (None, None);
    while let [flag, path, more @ ..] = flags {
        match flag.as_str() {
            "--scene" if source.is_none() => source = Some(Path::new(path)),
            "-o" if dest.is_none() && !check => dest = Some(Path::new(path)),
            _ => return Err(HELP.into()),
        }
        flags = more;
    }
    if !flags.is_empty() || (!check && dest.is_none()) {
        return Err(HELP.into());
    }
    let mut bytes = vec![];
    File::open(input)?
        .take(MAX_SCENE_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_SCENE_BYTES {
        return Err("wiring plan exceeds 8 MiB".into());
    }
    let plan = parse_unique(&bytes)?;
    let session = source
        .map(read_scene)
        .transpose()?
        .unwrap_or_else(Session::default);
    wiring::run(&session, plan, dest, false)
}
