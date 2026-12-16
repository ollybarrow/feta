use super::plan::Plan;
use feta::{
    exchange, glb,
    model::Scene,
    operations::{output_directory, Fault},
    preview,
    protocol::MAX_INPUT,
    session::Session,
};
use serde::{de::DeserializeOwned, Serialize};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{Read, Write},
    path::Path,
};

const MAX_VERTICES: usize = 1_000_000;
const SINGLE_SCENE_PARTS: usize = 512;

pub(super) struct Assembly {
    name: String,
    components: BTreeMap<usize, Session>,
    parts: usize,
    vertices: usize,
}

pub(crate) fn source_bytes(value: &impl Serialize) -> Result<Option<Vec<u8>>, Fault> {
    let mut bytes = serde_json::to_vec_pretty(value)?;
    if bytes.len() > MAX_INPUT {
        bytes = serde_json::to_vec(value)?;
    }
    if bytes.len() > MAX_INPUT {
        return Ok(None);
    }
    if bytes.len() < MAX_INPUT {
        bytes.push(b'\n');
    }
    Ok(Some(bytes))
}

impl Assembly {
    pub(super) fn new(name: &str) -> Self {
        Self {
            name: name.into(),
            components: BTreeMap::new(),
            parts: 0,
            vertices: 0,
        }
    }

    pub(super) fn prepare(id: &str, mut scene: Scene) -> Result<Session, Fault> {
        if scene.parts.is_empty() {
            return Err(format!("component {id} has no parts").into());
        }
        for part in &mut scene.parts {
            if !feta::model::valid_name(&part.name) {
                return Err(format!("component {id} has invalid part name {:?}", part.name).into());
            }
            part.name = format!("{id}/{}", part.name);
        }
        let mut session = Session::default();
        session
            .load(scene)
            .map_err(|e| format!("component {id}: {e}"))?;
        Ok(session)
    }

    pub(super) fn insert(&mut self, index: usize, session: Session) -> Result<(), Fault> {
        let meshes = session.meshes();
        let count = meshes.iter().map(|m| m.positions.len()).sum::<usize>();
        if self.vertices + count > MAX_VERTICES {
            return Err(format!("assembly exceeds {MAX_VERTICES} vertices").into());
        }
        self.vertices += count;
        self.parts += meshes.len();
        self.components.insert(index, session);
        Ok(())
    }

    pub(super) fn joined_source(&self) -> Result<Option<Vec<u8>>, Fault> {
        if self.parts > SINGLE_SCENE_PARTS {
            return Ok(None);
        }
        let parts = self
            .components
            .values()
            .flat_map(|s| s.scene().parts)
            .collect();
        source_bytes(&Scene {
            version: 1,
            name: self.name.clone(),
            parts,
        })
    }

    pub(super) fn write(&self, output: &Path) -> Result<Value, Fault> {
        let parent = output_directory(output)?;
        let meshes: Vec<_> = self.components.values().flat_map(Session::meshes).collect();
        let ext = output.extension().and_then(|v| v.to_str());
        let (bytes, triangles, vertices) = if ext == Some("glb") {
            glb::packed_with_counts(&meshes)?
        } else {
            let bytes = match ext {
                Some("png") => preview::png(&meshes, "iso", 384)?,
                _ => ext
                    .and_then(exchange::Format::from_extension)
                    .ok_or("assembly output must end in .glb, .png, .step, .stp, .obj, .stl, .iges, .igs, .3mf, .usdz, .ply, .fbx, .dxf, .pdf or .svg")?
                    .encode(&meshes)?,
            };
            (
                bytes,
                meshes.iter().map(|m| m.indices.len() / 3).sum(),
                self.vertices,
            )
        };
        let mut temp = tempfile::NamedTempFile::new_in(parent)?;
        temp.write_all(&bytes)?;
        temp.persist(output).map_err(|e| e.error)?;
        Ok(
            json!({"name": self.name, "jobs": self.components.len(), "parts": self.parts,
            "triangles": triangles, "vertices": vertices, "path": output, "bytes": bytes.len()}),
        )
    }
}

fn read_source<T: DeserializeOwned>(
    path: &Path,
    existing_output: Option<&Path>,
) -> Result<T, Fault> {
    if let Some(output) = existing_output {
        if output == path.canonicalize()? {
            return Err(format!("output would replace project source {}", path.display()).into());
        }
    }
    let mut data = Vec::new();
    File::open(path)
        .and_then(|f| f.take(MAX_INPUT as u64 + 1).read_to_end(&mut data))
        .map_err(|e| format!("could not read {}: {e}", path.display()))?;
    if data.len() > MAX_INPUT {
        return Err(format!("{} exceeds 8 MiB", path.display()).into());
    }
    serde_json::from_slice(&data).map_err(|e| format!("invalid {}: {e}", path.display()).into())
}

pub fn assemble(project: &str, output: &str) -> Result<Value, Fault> {
    let project = Path::new(project);
    let output = Path::new(output);
    let existing = if output.try_exists()? {
        Some(fs::canonicalize(output)?)
    } else {
        None
    };
    let plan: Plan = read_source(&project.join("plan.json"), existing.as_deref())?;
    plan.validate()?;
    let mut assembled = Assembly::new(&plan.name);
    for (index, job) in plan.jobs.iter().enumerate() {
        let path = project.join("jobs").join(format!("{}.json", job.id));
        let session = Assembly::prepare(&job.id, read_source(&path, existing.as_deref())?)?;
        assembled.insert(index, session)?;
    }
    assembled.write(output)
}

#[test]
fn assembly_counts_describe_the_packed_geometry_after_welding() {
    let panel = json!({
        "type":"mesh", "positions":[[0,0,0],[1,0,0],[0,1,0],[0,1,0]],
        "indices":[0,1,2,0,1,3]
    });
    let scene = serde_json::from_value(json!({
        "version":1, "name":"Plate", "parts":[{"name":"panel", "shape":panel}]
    }))
    .unwrap();
    let mut assembly = Assembly::new("Plate");
    let session = Assembly::prepare("surface", scene).unwrap();
    assembly.insert(0, session).unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let output = tmp.path().join("model.glb");
    let report = assembly.write(&output).unwrap();
    assert_eq!(report["vertices"], 3);
    assert_eq!(report["triangles"], 1);
    let parts = feta::inspect::part_bounds(&output).unwrap();
    assert_eq!(parts.len(), 1);
    assert_eq!(parts[0].name, "surface/panel");
}
