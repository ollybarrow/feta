use super::{atomic_write, extension, output_directory, Fault, Session};
use crate::{exchange, glb};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use std::path::Path;

enum Format {
    Packed,
    Standard,
    Json,
    Exchange(exchange::Format),
}

impl Format {
    fn parse(extension: &str, standard: Option<bool>) -> Result<Self, Fault> {
        match (extension, standard) {
            ("glb", Some(true)) => Ok(Self::Standard),
            ("glb", _) => Ok(Self::Packed),
            (_, Some(_)) => Err("standard is only valid for GLB exports".into()),
            ("json", None) => Ok(Self::Json),
            (ext, None) => exchange::Format::from_extension(ext)
                .map(Self::Exchange)
                .ok_or_else(|| "expected glb, json, step, stp, obj, stl, 3mf, ply, usdz, fbx, iges, igs, dxf, svg or pdf".into()),
        }
    }

    fn encode(&self, s: &Session) -> Result<Vec<u8>, Fault> {
        match self {
            Self::Standard => Ok(glb::standard(&s.meshes())?),
            Self::Packed => Ok(glb::packed(&s.meshes())?),
            Self::Exchange(format) => Ok(format.encode(&s.meshes())?),
            Self::Json => {
                let mut bytes = serde_json::to_vec_pretty(&s.scene())?;
                bytes.push(b'\n');
                Ok(bytes)
            }
        }
    }

    fn metadata(&self) -> (String, &'static str) {
        let (stem, ext, mime) = match self {
            Self::Standard => ("model-standard", "glb", "model/gltf-binary"),
            Self::Packed => ("model", "glb", "model/gltf-binary"),
            Self::Json => ("model", "json", "application/json"),
            Self::Exchange(f) => ("model", f.extension(), f.mime_type()),
        };
        (format!("{stem}.{ext}"), mime)
    }
}

/// Write one immutable revision to a new directory. A failed encoder must
/// never leave a published directory containing only part of the requested set.
pub fn batch(s: &Session, formats: &[String], dir: &str) -> Result<Value, Fault> {
    if formats.is_empty() {
        return Err("batch requires at least one format".into());
    }
    let dest = Path::new(dir);
    let parent = output_directory(dest)?;
    if dest.try_exists()? {
        return Err("choose a new batch output directory".into());
    }
    let mut names = std::collections::HashSet::new();
    let mut outputs = Vec::new();
    for ext in formats {
        let format = Format::parse(ext, None)?;
        let (name, mime) = format.metadata();
        if !names.insert(name.clone()) {
            return Err(format!("duplicate batch output {name}").into());
        }
        outputs.push((format, name, mime));
    }
    let tmp = tempfile::Builder::new()
        .prefix(".feta-batch-")
        .tempdir_in(parent)?;
    let mut files = Vec::new();
    for (format, name, mime) in outputs {
        let bytes = format.encode(s)?;
        std::fs::write(tmp.path().join(&name), &bytes)?;
        files.push(json!({"filename":name, "mimeType":mime,"bytes":bytes.len()}));
    }
    let manifest = json!({"revision":s.revision,"scene":s.summary()["name"],"files":files});
    std::fs::write(
        tmp.path().join("manifest.json"),
        serde_json::to_vec_pretty(&manifest)?,
    )?;
    if dest.try_exists()? {
        return Err("batch output appeared during export".into());
    }
    std::fs::rename(tmp.path(), dest)?;
    Ok(json!({"dir":dir,"revision":s.revision,"files":files}))
}

pub(in crate::operations) fn inline(
    s: &Session,
    format: &str,
    standard: Option<bool>,
) -> Result<Value, Fault> {
    let format = Format::parse(format, standard)?;
    let (filename, mime) = format.metadata();
    let data = format.encode(s)?;
    let mut artifact = json!({
        "filename":filename, "mimeType":mime, "bytes":data.len(), "revision":s.revision
    });
    artifact["dataBase64"] = Value::String(STANDARD.encode(data));
    Ok(artifact)
}

/// Export a scene in the format selected by its extension.
pub fn export(s: &Session, path: &str) -> Result<Value, Fault> {
    save(s, path, None)
}

/// Export an uncompressed GLB for viewers without meshopt support.
pub fn export_standard(s: &Session, path: &str) -> Result<Value, Fault> {
    save(s, path, Some(true))
}

pub(in crate::operations) fn save(
    s: &Session,
    path: &str,
    standard: Option<bool>,
) -> Result<Value, Fault> {
    let ext = extension(path).ok_or("export path needs a file extension")?;
    let format = Format::parse(ext, standard)?;
    let mut out = s.summary();
    let data = match format {
        Format::Packed => {
            let (data, triangles, vertices) = glb::packed_with_counts(&s.meshes())?;
            out["triangles"] = json!(triangles);
            out["vertices"] = json!(vertices);
            data
        }
        _ => format.encode(s)?,
    };
    atomic_write(path, &data)?;
    out["path"] = json!(path);
    out["bytes"] = json!(data.len());
    Ok(out)
}
