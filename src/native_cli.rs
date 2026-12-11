use feta::{
    inspect,
    model::project,
    operations::{self, Fault},
};
use serde_json::{json, Value};
use std::{fs::File, io::Read, path::Path};

pub fn render(args: &[String]) -> Result<Value, Fault> {
    let [model, flag, output, rest @ ..] = args else {
        return Err("render MODEL.glb -o DIR [--camera FILE] [--focal FILE] [--registered REGISTRATION IMAGE]".into());
    };
    if flag != "-o" {
        return Err("render expects -o DIR".into());
    }
    let (mut camera, mut focal, mut registration) = (None, None, None);
    let mut remainder = rest;
    loop {
        remainder = match remainder {
            [] => break,
            [flag, path, next @ ..] if flag == "--camera" && camera.is_none() => {
                camera = Some(Path::new(path));
                next
            }
            [flag, path, next @ ..] if flag == "--focal" && focal.is_none() => {
                focal = Some(Path::new(path));
                next
            }
            [flag, path, image, next @ ..] if flag == "--registered" && registration.is_none() => {
                registration = Some((Path::new(path), Path::new(image)));
                next
            }
            _ => return Err("unknown, repeated or incomplete render flag".into()),
        };
    }
    inspect::render(
        Path::new(model),
        Path::new(output),
        camera,
        focal,
        registration,
    )?;
    Ok(json!({"views":output}))
}

pub fn project(scene: &str, plan: &str, output: &str) -> Result<Value, Fault> {
    const LIMIT: u64 = 2 << 20;
    if !output.ends_with(".json") {
        return Err("projection output must end in .json".into());
    }
    let session = operations::read_scene(Path::new(scene))?;
    let mut bytes = Vec::new();
    File::open(plan)?.take(LIMIT + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > LIMIT {
        return Err("projection plan exceeds 2 MiB".into());
    }
    let plan: project::Projection = serde_json::from_slice(&bytes)?;
    let meshes = session.meshes();
    let mesh = meshes
        .iter()
        .find(|m| m.name == plan.part)
        .ok_or("unknown projection part")?;
    let points = plan.cast(mesh)?;
    let hits = points.iter().filter(|p| p.is_some()).count();
    operations::atomic_write(output, &serde_json::to_vec(&points)?)?;
    Ok(json!({"path":output,"hits":hits,"misses":points.len() - hits}))
}

pub fn audit(model: &str, plan: &str) -> Result<feta::audit::Report, Fault> {
    let mut input = String::new();
    File::open(plan)?.take(65537).read_to_string(&mut input)?;
    let checks = feta::audit::Plan::parse(&input)?;
    Ok(checks.inspect(Path::new(model))?)
}
