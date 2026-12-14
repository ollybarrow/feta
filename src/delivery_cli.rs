use feta::{
    drawing,
    operations::{batch, read_scene, write_new, Fault},
};
use serde_json::{json, Value};
use std::path::Path;

const DRAW: &str = "feta draw SCENE.json [--view sheet|front|side|top] [--section-mm N] -o NEW.svg|NEW.pdf|NEW.dxf
Sections cut at world Z (front), X (side) or Y (top) in millimetres.
The default is a dimensioned sheet, or front for a section. Use a single DXF view for 1:1 geometry.";
const BATCH: &str = "feta batch SCENE.json --formats glb,step,stl,3mf,obj,ply,fbx,usdz,iges,dxf,svg,pdf,json -o NEW_DIR
Choose a comma-separated list of formats. Files and a manifest are published together.";

pub fn run(cmd: &str, args: &[String]) -> Result<Value, Fault> {
    let help = if cmd == "batch" { BATCH } else { DRAW };
    if args.is_empty() || args == ["--help"] || args == ["-h"] {
        return Ok(json!({"usage":help}));
    }
    let [input, flags @ .., o, output] = args else {
        return Err(help.into());
    };
    if o != "-o" {
        return Err(help.into());
    }
    if cmd == "batch" {
        let [flag, formats] = flags else {
            return Err(help.into());
        };
        if flag != "--formats" {
            return Err(help.into());
        }
        let formats: Vec<_> = formats
            .split(',')
            .map(|x| x.trim().to_ascii_lowercase())
            .collect();
        return batch(&read_scene(Path::new(input))?, &formats, output);
    }
    let mut view = None;
    let mut section = None;
    let mut opts = flags.iter();
    while let Some(flag) = opts.next() {
        let value = opts.next().ok_or(help)?;
        match flag.as_str() {
            "--view" if view.is_none() => view = Some(value.as_str()),
            "--section-mm" if section.is_none() => {
                section = Some(value.parse::<f64>().map_err(|_| help)?)
            }
            _ => return Err(help.into()),
        }
    }
    let view = view.unwrap_or(if section.is_some() { "front" } else { "sheet" });
    let path = Path::new(output);
    let ext = path.extension().and_then(|e| e.to_str()).ok_or(help)?;
    let s = read_scene(Path::new(input))?;
    let data = drawing::encode(&s.meshes(), ext, view, section)?;
    write_new(path, &data, |_| Ok(()))?;
    Ok(json!({"path":path, "view":view, "section_mm":section, "bytes":data.len()}))
}
