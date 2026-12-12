use super::optimize;
use crate::{
    inspect::{self, access::Document},
    operations::{self, Fault},
};
use serde_json::{json, Value};
use std::{collections::HashSet, path::Path};

const USAGE: &str = "optimize MODEL.glb [--meshopt [--keep-positions NAME]...] -o NEW.glb";

pub fn run(args: &[String]) -> Result<Value, Fault> {
    let (input, options) = args.split_first().ok_or(USAGE)?;
    let mut flags = options.iter();
    let mut packed = false;
    let mut keep = HashSet::new();
    let mut output = None;
    while let Some(flag) = flags.next() {
        match flag.as_str() {
            "--meshopt" if !packed => packed = true,
            "--keep-positions" if keep.insert(flags.next().ok_or(USAGE)?.as_str()) => (),
            "-o" if output.is_none() => output = flags.next(),
            _ => return Err(USAGE.into()),
        }
    }
    let output = output.ok_or(USAGE)?;
    if !input.ends_with(".glb") || !output.ends_with(".glb") || (!packed && !keep.is_empty()) {
        return Err(USAGE.into());
    }
    let size = std::fs::metadata(input)?.len();
    let doc = Document::open(Path::new(input))?;
    let (bytes, before, after) = optimize(&doc, packed, &keep, false)?;
    operations::write_new(Path::new(output), &bytes, |path| {
        inspect::part_bounds(path).map(|_| ())
    })?;
    Ok(json!({
        "path":output,"meshopt":packed,"bytes_before":size,"bytes_after":bytes.len(),
        "triangles_before":before.triangles,"triangles_after":after.triangles,
        "vertices_before":before.vertices,"vertices_after":after.vertices,
        "materials_before":before.materials,"materials_after":after.materials
    }))
}
