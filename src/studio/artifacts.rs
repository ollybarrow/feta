use super::{focal::FrozenFocals, options::Options, registration::FrozenRegistration};
use feta::{glb, model::Scene, operations::Fault, session::Session};
use serde_json::Value;
use std::{
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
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

pub(super) fn native(source: &Path, out: &Path) -> Result<(), Fault> {
    let mut bytes = Vec::new();
    regular(&source.join("scene.json"))?
        .take((1 << 23) + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > 1 << 23 {
        return Err("editable scene exceeds 8 MiB".into());
    }
    let scene: Scene = serde_json::from_slice(&bytes)?;
    if scene.parts.is_empty() {
        return Err("editable scene has no parts".into());
    }
    let mut session = Session::default();
    session.load(scene)?;
    fs::write(out, glb::encode(&session.meshes())?)?;
    Ok(())
}

pub(super) fn validate_model(path: &Path) -> Result<(), Fault> {
    let mut file = regular(path)?;
    let size = file.metadata()?.len();
    let mut header = [0u8; 20];
    file.read_exact(&mut header)?;
    let number = |b: &[u8]| u32::from_le_bytes(b.try_into().expect("four bytes")) as u64;
    let json_size = number(&header[12..16]);
    if &header[..4] != b"glTF"
        || number(&header[4..8]) != 2
        || number(&header[8..12]) != size
        || &header[16..20] != b"JSON"
        || json_size + 20 > size
        || json_size > 64 << 20
    {
        return Err("invalid or unsupported GLB 2.0 header".into());
    }
    let doc: Value = serde_json::from_reader(file.take(json_size))?;
    if doc["meshes"].as_array().is_none_or(Vec::is_empty) {
        return Err("GLB has no meshes".into());
    }
    for key in ["buffers", "images"] {
        for item in doc[key].as_array().into_iter().flatten() {
            if item
                .get("uri")
                .is_some_and(|v| !v.as_str().is_some_and(|s| s.starts_with("data:")))
            {
                return Err(format!("GLB must embed all {key}").into());
            }
        }
    }
    Ok(())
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
    let scripts = tempfile::tempdir()?;
    let script = scripts.path().join("render.py");
    fs::write(&script, include_bytes!("render.py"))?;
    fs::write(
        scripts.path().join("registration.py"),
        include_bytes!("registration.py"),
    )?;
    fs::write(scripts.path().join("focal.py"), include_bytes!("focal.py"))?;
    let log = File::create(round.join("render.log"))?;
    let mut cmd = Command::new(&opts.blender);
    cmd.current_dir(round)
        .args([
            "--background",
            "--factory-startup",
            "--disable-autoexec",
            "--python-exit-code",
            "1",
            "--python",
        ])
        .arg(script)
        .arg("--")
        .arg(model)
        .arg(&views);
    let cam = source.join("camera.json");
    if cam.try_exists()? {
        let _ = regular(&cam)?;
        cmd.arg(cam);
    }
    if let Some(reg) = registration {
        cmd.arg("--registration")
            .arg(&reg.file)
            .arg(&reg.reference_image);
    }
    if let Some(focals) = focals {
        cmd.arg("--focal").arg(&focals.file);
    }
    let status = cmd
        .stdout(log.try_clone()?)
        .stderr(log)
        .stdin(Stdio::null())
        .status()?;
    if !status.success() {
        return Err(format!(
            "Blender render failed ({status}); see {}",
            round.join("render.log").display()
        )
        .into());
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
