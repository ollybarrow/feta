use super::{focal::FrozenFocals, options::Options, registration::FrozenRegistration};
use feta::{
    glb,
    operations::{self, Fault},
};
use serde_json::Value;
use std::{
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
};

fn regular(path: &Path) -> Result<File, Fault> {
    if !fs::symlink_metadata(path)?.is_file() {
        return Err(format!("expected regular file {}", path.display()).into());
    }
    Ok(File::open(path)?)
}

pub(super) fn rebuild_notes(source: &Path) -> Result<(), Fault> {
    let path = source.join("REBUILD.md");
    if !path.is_file() || regular(&path)?.metadata()?.len() == 0 {
        return Err("provide REBUILD.md with the commands to regenerate the finished GLB from the editable project".into());
    }
    Ok(())
}

pub(super) fn build(opts: &Options, source: &Path, round: &Path) -> Result<PathBuf, Fault> {
    let scene = round.join("scene.json");
    let canonical = regular(&source.join("scene.json"))?;
    let mut snapshot = File::create(&scene)?;
    let limit = operations::MAX_SCENE_BYTES;
    if std::io::copy(&mut canonical.take(limit + 1), &mut snapshot)? > limit {
        return Err(format!("editable scene exceeds {limit} bytes").into());
    }
    drop(snapshot);
    let session = operations::read_scene(&scene)?;
    let meshes = session.meshes();
    if meshes.is_empty() {
        return Err("editable scene has no parts".into());
    }
    let model = round.join("model.glb");
    // Audit, render and publish the same bytes. The explicit external
    // renderer needs a standard GLB it can import without a meshopt decoder.
    let bytes = if opts.blender.is_some() {
        glb::standard(&meshes)?
    } else {
        glb::packed(&meshes)?
    };
    fs::write(&model, bytes)?;
    Ok(model)
}

pub(super) fn render(
    opts: &Options,
    model: &Path,
    source: &Path,
    round: &Path,
    registration: Option<&FrozenRegistration>,
    focals: Option<&FrozenFocals>,
) -> Result<Vec<PathBuf>, Fault> {
    let views = round.join("views");
    fs::create_dir(&views)?;
    let camera_source = source.join("camera.json");
    let camera = if camera_source.try_exists()? {
        regular(&camera_source)?;
        let snapshot = round.join("camera.json");
        fs::copy(camera_source, &snapshot)?;
        Some(snapshot)
    } else {
        None
    };
    if let Some(blender) = &opts.blender {
        super::blender::render(
            blender,
            model,
            &views,
            round,
            camera.as_deref(),
            registration,
            focals,
        )?;
    } else {
        feta::inspect::render(
            model,
            &views,
            camera.as_deref(),
            focals.map(|f| f.file.as_path()),
            registration.map(|r| (r.file.as_path(), r.reference_image.as_path())),
        )?;
    }
    let mut required = vec![
        "hero.png",
        "side.png",
        "front.png",
        "detail.png",
        "board.png",
    ];
    if registration.is_some() {
        required.push("registered.png");
    }
    let focal_images: Vec<_> = (1..=focals.map_or(0, |f| f.count))
        .map(|n| format!("focal-{n:02}.png"))
        .collect();
    if focals.is_some() {
        required.push("focal.png");
    }
    for name in required
        .into_iter()
        .chain(focal_images.iter().map(String::as_str))
    {
        let mut signature = [0; 8];
        regular(&views.join(name))?.read_exact(&mut signature)?;
        if &signature != b"\x89PNG\r\n\x1a\n" {
            return Err(format!("renderer produced invalid {name}").into());
        }
    }
    let _inspection: Value = serde_json::from_reader(regular(&views.join("inspection.json"))?)?;
    let mut images = vec![
        views.join("board.png"),
        views.join("hero.png"),
        views.join("detail.png"),
    ];
    if registration.is_some() {
        images.push(views.join("registered.png"));
    }
    if focals.is_some() {
        images.push(views.join("focal.png"));
    }
    Ok(images)
}
