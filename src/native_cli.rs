use feta::{
    model::project,
    operations::{self, Fault},
};
use serde_json::{json, Value};
use std::{fs::File, io::Read, path::Path};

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
