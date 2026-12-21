//! Validate the complete motion before opening the encoder or a remote provider.
use crate::{mechanical_cli, versioning::files};
use feta::{
    inspect::{
        import,
        video::{Storyboard, Video},
    },
    motion,
    operations::Fault,
    protocol::parse_unique,
};
use std::{fs::File, io::Read, path::Path};

fn sidecar(path: &str, label: &str) -> Result<Vec<u8>, Fault> {
    const LIMIT: u64 = 256 * 1024;
    let mut data = Vec::new();
    File::open(path)?.take(LIMIT + 1).read_to_end(&mut data)?;
    if data.len() as u64 > LIMIT {
        return Err(format!("{label} exceeds 256 KiB").into());
    }
    Ok(data)
}

pub(super) fn read(path: &str) -> Result<Storyboard, Fault> {
    Ok(serde_json::from_slice(&sidecar(path, "storyboard")?)?)
}

pub(super) fn callouts(path: &str) -> Result<serde_json::Value, Fault> {
    Ok(parse_unique(&sidecar(path, "callout plan")?)?)
}

pub(super) fn open(
    input: &str,
    board: &Storyboard,
    plan: Option<&str>,
    play: bool,
) -> Result<Video, Fault> {
    match (plan, play) {
        (None, false) => Ok(Video::open(Path::new(input), board)?),
        (Some(_), true) => Err("choose --motion PLAN.json or --play".into()),
        (None, true) if input.ends_with(".glb") => {
            Ok(Video::from_animation(mechanical_cli::read(input)?, board)?)
        }
        (None, true) => Err("--play needs an animated Feta GLB".into()),
        (Some(path), false) => {
            let spec = parse_unique(&files::input(path)?)?;
            if input.ends_with(".json") {
                return Ok(Video::from_snapshot_motion(
                    &files::initial(input)?,
                    board,
                    &spec,
                )?);
            }
            if !input.ends_with(".glb") {
                return Err("--motion needs a scene, snapshot or static GLB".into());
            }
            let source = import::glb(&mechanical_cli::read(input)?)?;
            let result = motion::animate_glb(
                &source.base,
                &source.meshes,
                &spec,
                &Default::default(),
                false,
            )?;
            let bytes = result
                .model
                .ok_or("motion checks failed; inspect the report from feta animate")?;
            Ok(Video::from_animation(bytes, board)?)
        }
    }
}

pub(super) fn save(board: &Storyboard, output: Option<&str>) -> Result<serde_json::Value, Fault> {
    // Keep the same short f32 decimals on stdout and in the editable file.
    let bytes = serde_json::to_vec_pretty(board)?;
    if let Some(dest) = output {
        if !dest.ends_with(".json") {
            return Err("a storyboard must end in .json".into());
        }
        feta::operations::write_new(Path::new(dest), &bytes, |_| Ok(()))?;
    }
    Ok(serde_json::from_slice(&bytes)?)
}
