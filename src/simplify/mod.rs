//! Simplify editable construction parameters before tessellation.
pub(crate) mod curves;
mod indexed;
#[cfg(test)]
mod tests;

use crate::{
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

fn reduce(
    scene: &mut Scene,
    before: &[&Mesh],
    chord_mm: f64,
    keep: &HashSet<&str>,
) -> Result<usize, Fault> {
    for name in keep {
        if !scene.parts.iter().any(|p| p.name == *name) {
            return Err(format!("unknown part to keep: {name:?}").into());
        }
    }
    let mut changed = 0;
    for (part, original) in scene.parts.iter_mut().zip(before) {
        if keep.contains(part.name.as_str()) {
            continue;
        }
        let mut next = part.clone();
        curves::reduce(&mut next.shape, chord_mm / 1000.);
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
    let (bytes, mut report) = simplify(&input, opts.chord_mm, &opts.keep)?;
    report["path"] = json!(opts.output);
    operations::write_new(opts.output, &bytes, |_| Ok(()))?;
    Ok(report)
}

pub(crate) fn from_session(
    input: &Session,
    chord_mm: f64,
    keep: &[String],
) -> Result<Value, Fault> {
    if chord_mm <= 0. || !chord_mm.is_finite() || chord_mm / 1000. == 0. {
        return Err("expected positive chordMm".into());
    }
    let names: HashSet<_> = keep.iter().map(String::as_str).collect();
    if names.len() != keep.len() {
        return Err("keep names must be distinct".into());
    }
    let (bytes, mut report) = simplify(input, chord_mm, &names)?;
    report["scene"] = serde_json::from_slice(&bytes)?;
    Ok(report)
}

fn simplify(
    input: &Session,
    chord_mm: f64,
    keep: &HashSet<&str>,
) -> Result<(Vec<u8>, Value), Fault> {
    let mut scene = input.scene();
    let changed = reduce(&mut scene, &input.meshes(), chord_mm, keep)?;
    let bytes = serde_json::to_vec(&scene)?;
    if bytes.len() as u64 > operations::MAX_SCENE_BYTES {
        return Err("simplified JSON exceeds 8 MiB".into());
    }
    let mut output = Session::default();
    output.load(scene)?;
    crate::glb::standard(&output.meshes())?;
    let info = output.summary();
    Ok((
        bytes,
        json!({
            "chord_mm":chord_mm,
            "parts":info["parts"], "changed_parts":changed,
            "triangles_before":input.summary()["triangles"], "triangles_after":info["triangles"],
            "vertices_before":input.summary()["vertices"], "vertices_after":info["vertices"]
        }),
    ))
}
