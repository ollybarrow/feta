use feta::operations::Fault;
use std::{
    env, fs,
    path::{Path, PathBuf},
};

pub(super) struct Options {
    pub started: std::time::Instant,
    pub parallel: Option<usize>,
    pub team: Option<super::design::Team>,
    pub brief: String,
    pub output: PathBuf,
    pub references: Vec<PathBuf>,
    pub style_reference: Option<PathBuf>,
    pub measurements: Option<feta::audit::Plan>,
    pub research: bool,
    pub blender: Option<PathBuf>,
    pub codex: PathBuf,
    pub feta: PathBuf,
}

fn executable(name: &Path) -> Result<PathBuf, Fault> {
    if name.components().count() > 1 || name.is_absolute() {
        return fs::canonicalize(name)
            .map_err(|e| format!("cannot locate {}: {e}", name.display()).into());
    }
    let path = env::var_os("PATH").unwrap_or_default();
    for dir in env::split_paths(&path) {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Ok(candidate.canonicalize()?);
        }
        #[cfg(windows)]
        for ext in ["exe", "cmd", "bat"] {
            let file = candidate.with_extension(ext);
            if file.is_file() {
                return Ok(file.canonicalize()?);
            }
        }
    }
    Err(format!("could not find {} on PATH", name.display()).into())
}

fn image(value: &str) -> Result<PathBuf, Fault> {
    let path = Path::new(value)
        .canonicalize()
        .map_err(|e| format!("cannot open image {value:?}: {e}"))?;
    if !path.is_file() {
        return Err(format!("image is not a file: {value}").into());
    }
    Ok(path)
}

pub(super) fn parse(args: &[String]) -> Result<Options, Fault> {
    let usage = "feta studio BRIEF -o NEW_DIR [--parallel 2..4] [--reference IMAGE]... [--style IMAGE] [--research | --blender EXECUTABLE]";
    let (brief, flags) = args.split_first().ok_or(usage)?;
    if brief.trim().is_empty() || brief.starts_with("--") {
        return Err(usage.into());
    }
    let mut output = None;
    let mut research = false;
    let mut parallel = None;
    let mut blender = None;
    let mut references = Vec::new();
    let mut style_reference = None;
    let mut flags = flags.iter();
    while let Some(flag) = flags.next() {
        if flag == "--research" && !research && blender.is_none() {
            research = true;
            continue;
        }
        let value = flags.next().ok_or(usage)?;
        match flag.as_str() {
            "-o" if output.is_none() => output = Some(PathBuf::from(value)),
            "--parallel" if parallel.is_none() && blender.is_none() => {
                parallel = Some(
                    value
                        .parse::<usize>()
                        .ok()
                        .filter(|n| (2..=4).contains(n))
                        .ok_or("--parallel requires 2, 3 or 4 native Studio modelers")?,
                );
            }
            "--blender" if blender.is_none() && !research && parallel.is_none() => {
                blender = Some(PathBuf::from(value))
            }
            "--reference" => references.push(image(value)?),
            "--style" if style_reference.is_none() => style_reference = Some(image(value)?),
            _ => return Err(usage.into()),
        }
    }
    let output = output.ok_or(usage)?;
    let blender = blender.as_deref().map(executable).transpose()?;
    let codex = executable(&PathBuf::from(
        env::var_os("FETA_CODEX").unwrap_or_else(|| "codex".into()),
    ))?;
    Ok(Options {
        started: std::time::Instant::now(),
        parallel,
        team: None,
        brief: brief.clone(),
        measurements: None,
        research,
        output,
        references,
        style_reference,
        blender,
        codex,
        feta: env::current_exe()?.canonicalize()?,
    })
}

impl Options {
    pub fn snapshot_inputs(&mut self, project: &Path) -> Result<(), Fault> {
        let inputs = project.join("inputs");
        fs::create_dir(&inputs)?;
        fs::write(inputs.join("brief.txt"), &self.brief)?;
        for (index, path) in self.references.iter_mut().enumerate() {
            snapshot_image(path, inputs.join(format!("reference-{}", index + 1)))?;
        }
        if let Some(style) = &mut self.style_reference {
            snapshot_image(style, inputs.join("style"))?;
        }
        Ok(())
    }
}

fn snapshot_image(path: &mut PathBuf, mut snapshot: PathBuf) -> Result<(), Fault> {
    if let Some(ext) = path.extension() {
        snapshot.set_extension(ext);
    }
    fs::copy(&*path, &snapshot)?;
    let mut permissions = fs::metadata(&snapshot)?.permissions();
    permissions.set_readonly(true);
    fs::set_permissions(&snapshot, permissions)?;
    *path = snapshot;
    Ok(())
}
