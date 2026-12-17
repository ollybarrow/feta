use super::{json, number, operations, Fault, HashSet, Path, Preview, Value};

const PREVIEW_USAGE: &str = "preview SCENE.json -o OUTPUT.png [--view iso|front|side|top] [--size PIXELS | --4k] [--transparent | --background studio|transparent|#RRGGBB] [--studio] [--samples N] [--exposure EV] [--keep-shadow] (4K selects 3840x2160 studio rendering)";

pub fn preview(args: &[String]) -> Result<Value, Fault> {
    let [path, rest @ ..] = args else {
        return Err(PREVIEW_USAGE.into());
    };
    if matches!(path.as_str(), "--help" | "-h") {
        return Ok(json!({"usage":PREVIEW_USAGE}));
    }
    let mut request = Preview::default();
    let mut output = None;
    let mut seen = HashSet::new();
    let mut args = rest.iter().map(String::as_str);
    while let Some(flag) = args.next() {
        if !seen.insert(flag) {
            return Err(format!("repeated preview option {flag}").into());
        }
        let mut value = || {
            args.next()
                .ok_or_else(|| format!("expected a value for {flag}"))
        };
        match flag {
            "-o" => output = Some(value()?),
            "--view" => request.view = Some(value()?.into()),
            "--size" => request.size = Some(number(value()?)?),
            "--4k" => request.resolution = Some("4k".into()),
            "--background" => request.background = Some(value()?.into()),
            "--transparent" => request.transparent = true,
            "--studio" => request.studio = true,
            "--keep-shadow" => request.keep_shadow = true,
            "--samples" => request.samples = Some(number(value()?)?),
            "--exposure" => request.exposure = Some(number(value()?)?),
            _ => return Err(PREVIEW_USAGE.into()),
        }
    }
    let output = output.ok_or(PREVIEW_USAGE)?;
    let session = operations::read_scene(Path::new(path))?;
    operations::save_preview_with_options(&session, output, &request)
}
