//! Read a Studio project in place, with optional native presentation.
//! The same timeline and control channel are available to headless clients.
mod frames;
mod project;
#[cfg(feature = "live")]
mod ui;
use crate::studio;
use feta::{
    exchange::Format,
    operations::{self, Fault},
    session::Session,
};
use frames::Paint;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub const HELP: &str = r#"Add --live to feta studio to open the native viewport at startup.
feta live PROJECT [--candidate ID] [--frame N] [--owners | --defects | --select PART]
    [--compare] [--snapshot NEW.png] | --json | --export NEW_FILE
feta live PROJECT [--candidate ID] [--frame N] --swarm [--snapshot NEW.png | --movie NEW.mp4]
feta live PROJECT pause | resume | redirect "DESIGN CHANGE" | cancel

Frames start at 1 and default to the latest checkpoint. The desktop window needs
cargo build --release --locked --features live. Control commands, JSON and file
exports also work with the default headless build. Use .glb for overlays.
Choose a build format except JSON for geometry or drawing exports.
--swarm stages a 10-second reconstruction of the checkpoint with animated cursors.
The optional MP4 export uses ffmpeg. Add --swarm to studio --live to follow builds."#;

#[derive(Default)]
struct View {
    candidate: Option<String>,
    frame: Option<usize>,
    paint: Option<Paint>,
    compare: bool,
    snapshot: Option<PathBuf>,
    swarm: bool,
    movie: Option<PathBuf>,
    export: Option<PathBuf>,
    json: bool,
}

fn flags(args: &[String]) -> Result<View, Fault> {
    let mut view = View::default();
    let mut args = args.iter();
    while let Some(flag) = args.next() {
        let mut take = || args.next().cloned().ok_or(HELP);
        match flag.as_str() {
            "--swarm" if !view.swarm => view.swarm = true,
            "--movie" if view.movie.is_none() => view.movie = Some(take()?.into()),
            "--json" if !view.json => view.json = true,
            "--compare" if !view.compare => view.compare = true,
            "--owners" if view.paint.is_none() => view.paint = Some(Paint::Owners),
            "--defects" if view.paint.is_none() => view.paint = Some(Paint::Defects),
            "--select" if view.paint.is_none() => view.paint = Some(Paint::Select(take()?)),
            "--frame" if view.frame.is_none() => {
                view.frame = Some(
                    take()?
                        .parse::<usize>()
                        .ok()
                        .filter(|n| *n > 0)
                        .ok_or("expected a frame number starting at 1")?,
                )
            }
            "--candidate" if view.candidate.is_none() => view.candidate = Some(take()?),
            "--snapshot" if view.snapshot.is_none() => view.snapshot = Some(take()?.into()),
            "--export" if view.export.is_none() => view.export = Some(take()?.into()),
            _ => return Err(HELP.into()),
        }
    }
    if (view.movie.is_some() && (!view.swarm || view.snapshot.is_some()))
        || (view.swarm
            && (view.compare || view.paint.is_some() || view.export.is_some() || view.json))
        || (view.json && (view.paint.is_some() || view.export.is_some()))
        || ((view.json || view.export.is_some()) && (view.compare || view.snapshot.is_some()))
    {
        return Err(HELP.into());
    }
    Ok(view)
}

pub fn start(args: &[String]) -> Result<Value, Fault> {
    if !args.iter().any(|s| s == "--live") {
        return studio::run(args);
    }
    let mut args = args.to_vec();
    args.remove(args.iter().position(|s| s == "--live").unwrap());
    let mut view = View::default();
    if let Some(i) = args.iter().position(|s| s == "--swarm") {
        args.remove(i);
        view.swarm = true;
    }
    let root = args
        .windows(2)
        .find(|w| w[0] == "-o")
        .map(|w| PathBuf::from(&w[1]))
        .ok_or(HELP)?;
    if root.exists() {
        return Err("Studio requires a new project directory".into());
    }
    window(&root, view, Some(args))
}

pub fn run(args: &[String]) -> Result<Value, Fault> {
    let (dir, rest) = args.split_first().ok_or(HELP)?;
    if matches!(dir.as_str(), "--help" | "-h") {
        return Ok(json!({"usage":HELP}));
    }
    let root = Path::new(dir);
    if !root.is_dir() {
        return Err(format!("Studio project not found: {dir}").into());
    }
    match rest {
        [action] if matches!(action.as_str(), "pause" | "resume" | "cancel") => {
            return studio::control::submit(root, action, None)
        }
        [a, text] if a == "redirect" => return studio::control::submit(root, a, Some(text)),
        _ => {}
    }
    let view = flags(rest)?;
    let mut state = project::read(root, view.candidate.as_deref())?;
    let n = checked_frame(&view, state.frames.len())?;
    if view.json {
        if let Some(i) = n {
            state.frames[i].inspect()?;
        }
        return Ok(json!({"project":state,"frame":n.map(|i| i+1)}));
    }
    if let Some(path) = view.export {
        let f = &mut state.frames[n.ok_or("no frame yet")?];
        f.inspect()?;
        let paint = view.paint.unwrap_or(Paint::Original);
        let extension = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or_default();
        let format = Format::from_extension(extension);
        if format.is_none() && !extension.eq_ignore_ascii_case("glb") {
            return Err("checkpoint export expects .glb, .step, .stp, .obj, .stl, .iges, .igs, .3mf, .usdz, .ply, .fbx, .dxf, .pdf or .svg".into());
        }
        if format.is_some() && paint != Paint::Original {
            return Err("use .glb to keep checkpoint overlay colours".into());
        }
        let bytes = if let (None, Paint::Original, Some(glb)) = (format, &paint, &f.glb) {
            std::fs::read(glb)?
        } else {
            let mut session = Session::default();
            session.load(f.scene(paint)?)?;
            match format {
                Some(format) => format.encode(&session.meshes())?,
                None => feta::glb::packed(&session.meshes())?,
            }
        };
        operations::write_new(&path, &bytes, |_| Ok(()))?;
        return Ok(json!({"path":path,"frame":f.id,"bytes":bytes.len()}));
    }
    window(root, view, None)
}

fn checked_frame(view: &View, len: usize) -> Result<Option<usize>, Fault> {
    let n = view.frame.unwrap_or(len);
    if n > len || (view.compare && n < 2) {
        return Err(
            format!("choose a frame in 1..={len}, comparison requires a previous frame").into(),
        );
    }
    if (view.snapshot.is_some() || view.movie.is_some()) && len == 0 {
        return Err("no checkpoints to capture".into());
    }
    Ok(n.checked_sub(1))
}

#[cfg(not(feature = "live"))]
fn window(_: &Path, _: View, _: Option<Vec<String>>) -> Result<Value, Fault> {
    Err("Native Studio requires cargo build --release --locked --features live. Use --json to inspect without a window.".into())
}

#[cfg(feature = "live")]
use ui::window;
