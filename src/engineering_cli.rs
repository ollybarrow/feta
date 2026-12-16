use feta::{
    electronics, engineering,
    operations::{read_scene, Fault, MAX_SCENE_BYTES},
    protocol::parse_unique,
    session::Session,
    wiring,
};
use serde_json::{json, Value};
use std::{fs::File, io::Read, path::Path};

const WIRING: &str = "feta wiring catalog
feta wiring check PLAN.json [--scene SOURCE.json]
feta wiring [build] PLAN.json [--scene SOURCE.json] -o NEW_DIR

Route a harness on its own or add it to a copy of a model.
Use millimetres, Y up and connector.pin endpoints. See docs/wiring.md.
Build writes scene.json, model.glb, preview.png, wiring.html, wiring.svg,
cut-list.csv, pinout.csv, bom.csv, report.json and the editable plan.";

const BOARD: &str = "feta electronics catalog
feta electronics check PLAN.json|BOARD.kicad_pcb [--scene SOURCE.json]
feta electronics [build] PLAN.json|BOARD.kicad_pcb [--scene SOURCE.json] -o NEW_DIR

Create a two-layer PCB, schematic, viewer, netlist, 3D model and KiCad board.
See docs/electronics.md for supported geometry and design checks.";
const ASSEMBLY: &str = "feta assembly check SOURCE.json PLAN.json
feta assembly [build] SOURCE.json PLAN.json -o NEW_DIR
feta assembly disassemble SCENE.json [-o NEW_DIR] [--plan RULES.json]

Solve face, align, concentric and snap mates. Generate placement instructions
and optional exploded views. See docs/assembly.md.";
const TOLERANCE: &str = "feta tolerance check SOURCE.json PLAN.json
feta tolerance [build] SOURCE.json PLAN.json -o NEW_DIR

Calculate worst-case fits and stacks, adjust sizes and export tolerances.csv.
See docs/tolerance.md.";

pub fn run(op: &str, args: &[String]) -> Result<Value, Fault> {
    let help = match op {
        "electronics" => BOARD,
        "assembly" => ASSEMBLY,
        "tolerance" => TOLERANCE,
        _ => WIRING,
    };
    if args.is_empty() || args == ["-h"] || args.last().is_some_and(|a| a == "--help") {
        return Ok(json!({"usage":help}));
    }
    if args == ["catalog"] {
        return match op {
            "electronics" => Ok(electronics::catalog()),
            "wiring" => Ok(wiring::catalog()),
            _ => Err(help.into()),
        };
    }
    let (check, rest) = match args[0].as_str() {
        "check" => (true, &args[1..]),
        "build" => (false, &args[1..]),
        _ => (false, args),
    };
    let (mut source, rest) = if matches!(op, "assembly" | "tolerance") {
        let (scene, rest) = rest.split_first().ok_or(help)?;
        (Some(Path::new(scene)), rest)
    } else {
        (None, rest)
    };
    let (input, mut flags) = rest.split_first().ok_or(help)?;
    let mut dest = None;
    while let [flag, path, more @ ..] = flags {
        match flag.as_str() {
            "--scene" if source.is_none() => source = Some(Path::new(path)),
            "-o" if dest.is_none() && !check => dest = Some(Path::new(path)),
            _ => return Err(help.into()),
        }
        flags = more;
    }
    if !flags.is_empty() || (!check && dest.is_none()) {
        return Err(help.into());
    }
    let mut bytes = vec![];
    File::open(input)?
        .take(MAX_SCENE_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_SCENE_BYTES {
        return Err(format!("{op} plan exceeds 8 MiB").into());
    }
    let plan = if op == "electronics" && input.to_ascii_lowercase().ends_with(".kicad_pcb") {
        electronics::import(&bytes)?
    } else {
        parse_unique(&bytes)?
    };
    let session = source
        .map(read_scene)
        .transpose()?
        .unwrap_or_else(Session::default);
    if op == "wiring" {
        wiring::run(&session, plan, dest, false)
    } else {
        engineering::run(&session, op, plan, dest, false)
    }
}
