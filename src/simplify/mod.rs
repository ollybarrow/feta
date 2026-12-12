//! Simplify editable construction parameters before tessellation.
pub(crate) mod curves;
mod indexed;
#[cfg(test)]
mod tests;

use feta::{
    model::{self, Mesh, Scene},
    operations::{self, Fault},
    session::Session,
};
use serde_json::{json, Value};
use std::{collections::HashSet, path::Path};

const USAGE: &str = "simplify SCENE.json --chord-mm NUMBER [--keep NAME]... -o NEW.json";

struct Options<'a> {
    input: &'a Path,
    output: &'a Path,
    chord_mm: f64,
    keep: HashSet<&'a str>,
}

impl<'a> Options<'a> {
    fn parse(args: &'a [String]) -> Result<Self, Fault> {
        let (input, flags) = args.split_first().ok_or(USAGE)?;
        let (mut chord, mut output) = (None, None);
        let mut keep = HashSet::new();
        for pair in flags.chunks(2) {
            let [flag, value] = pair else {
                return Err(USAGE.into());
            };
            match flag.as_str() {
                "-o" if output.is_none() && value.ends_with(".json") => {
                    output = Some(Path::new(value))
                }
                "--chord-mm" if chord.is_none() => {
                    let mm = value.parse::<f64>().map_err(|_| USAGE)?;
                    if !mm.is_finite() || mm <= 0. || mm / 1000. == 0. {
                        return Err("--chord-mm needs a finite positive distance".into());
                    }
                    chord = Some(mm);
                }
                "--keep" if keep.insert(value.as_str()) => (),
                _ => return Err(USAGE.into()),
            }
        }
        Ok(Self {
            input: Path::new(input),
            output: output.ok_or(USAGE)?,
            chord_mm: chord.ok_or(USAGE)?,
            keep,
        })
    }
}

fn reduce(scene: &mut Scene, before: &[&Mesh], opts: &Options) -> Result<usize, Fault> {
    for name in &opts.keep {
        if !scene.parts.iter().any(|p| p.name == *name) {
            return Err(format!("unknown part to keep: {name:?}").into());
        }
    }
    let mut changed = 0;
    for (part, original) in scene.parts.iter_mut().zip(before) {
        if opts.keep.contains(part.name.as_str()) {
            continue;
        }
        let mut next = part.clone();
        curves::reduce(&mut next.shape, opts.chord_mm / 1000.);
        // A coarser path can fail cap triangulation or fold back on itself.
        // Validate before replacing even a single original part.
        if next.shape != part.shape
            && model::generate(&next).is_ok_and(|m| {
                m.indices.len() < original.indices.len()
                    && m.positions.len() <= original.positions.len()
            })
        {
            *part = next;
            changed += 1;
        }
    }
    Ok(changed)
}

pub fn run(args: &[String]) -> Result<Value, Fault> {
    let opts = Options::parse(args)?;
    let input = operations::read_scene(opts.input)?;
    let mut scene = input.scene();
    let changed = reduce(&mut scene, &input.meshes(), &opts)?;
    let bytes = serde_json::to_vec(&scene)?;
    if bytes.len() as u64 > operations::MAX_SCENE_BYTES {
        return Err("simplified JSON exceeds 8 MiB".into());
    }
    let mut output = Session::default();
    output.load(scene)?;
    feta::glb::standard(&output.meshes())?;
    operations::write_new(opts.output, &bytes, |_| Ok(()))?;
    let info = output.summary();
    Ok(json!({
        "path":opts.output, "chord_mm":opts.chord_mm,
        "parts":info["parts"], "changed_parts":changed,
        "triangles_before":input.summary()["triangles"], "triangles_after":info["triangles"],
        "vertices_before":input.summary()["vertices"], "vertices_after":info["vertices"]
    }))
}
