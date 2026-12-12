use super::{focal::FrozenFocals, registration::FrozenRegistration};
use feta::operations::Fault;
use std::{
    fs::{self, File},
    path::Path,
    process::{Command, Stdio},
};

pub(super) fn render(
    opts: &super::Options,
    model: &Path,
    views: &Path,
    round: &Path,
    camera: Option<&Path>,
    registration: Option<&FrozenRegistration>,
    focals: Option<&FrozenFocals>,
) -> Result<(), Fault> {
    let scripts = tempfile::tempdir()?;
    let script = scripts.path().join("render.py");
    fs::write(&script, include_bytes!("render.py"))?;
    fs::write(
        scripts.path().join("registration.py"),
        include_bytes!("registration.py"),
    )?;
    fs::write(scripts.path().join("focal.py"), include_bytes!("focal.py"))?;
    let log = File::create(round.join("render.log"))?;
    let mut cmd = Command::new(opts.blender.as_deref().ok_or("missing Blender path")?);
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
        .arg(views);
    if let Some(camera) = camera {
        cmd.arg(camera);
    }
    if let Some(reg) = registration {
        cmd.arg("--registration")
            .arg(&reg.file)
            .arg(&reg.reference_image);
    }
    if let Some(focals) = focals {
        cmd.arg("--focal").arg(&focals.file);
    }
    cmd.stdout(log.try_clone()?)
        .stderr(log)
        .stdin(Stdio::null());
    let status = opts.control.render(&mut cmd)?;
    if !status.success() {
        return Err(format!(
            "Blender render failed ({status}); see {}",
            round.join("render.log").display()
        )
        .into());
    }
    Ok(())
}
