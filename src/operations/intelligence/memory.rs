//! One immutable file per solution. Only the first line (searchable text)
//! needs to be read to find relevant designs. Geometry is opt-in both ways.
mod search;
use super::{text, Fault, Session};
use crate::model::valid_name;
pub(super) use search::retrieve;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    env, fs,
    io::{self, BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
};

const MAX_SLOTS: usize = 1024;
const MAX_HEADER: u64 = 32 << 10;
const MAX_RECORD: u64 = 2 << 20;

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Solution {
    title: String,
    solution: String,
    #[serde(default)]
    tags: Vec<String>,
    payload: Option<Value>,
    #[serde(default)]
    include_scene: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Header {
    title: String,
    solution: String,
    tags: Vec<String>,
    has_scene: bool,
    has_payload: bool,
    source_revision: u64,
}

fn tags(values: &[String]) -> Result<Vec<String>, Fault> {
    let mut keys = Vec::new();
    for tag in values {
        let key = tag.to_lowercase();
        if !valid_name(tag) || tag.chars().count() > 48 || keys.contains(&key) || keys.len() >= 16 {
            return Err(
                "supply at most 16 unique nonempty tags, each up to 48 characters and 128 bytes"
                    .into(),
            );
        }
        keys.push(key);
    }
    Ok(keys)
}

// The trusted operator configures the parent. The API has no path argument.
// Do not create the store on search or follow a symlink in place of it.
pub(in crate::operations) fn store(name: &'static str, create: bool) -> Result<PathBuf, Fault> {
    let base = match env::var_os("FETA_MEMORY_DIR") {
        Some(v) if v == "off" => return Err("Feta memory is disabled".into()),
        Some(v) => PathBuf::from(v),
        None => env::home_dir()
            .ok_or("set FETA_MEMORY_DIR to use local design memory")?
            .join(".local/share/feta"),
    };
    if !base.is_absolute() {
        return Err("FETA_MEMORY_DIR must be absolute or off".into());
    }
    let root = base.join(name);
    if create {
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.recursive(true).create(&root)?;
    }
    match root.symlink_metadata() {
        Ok(m) if !m.is_dir() => Err(format!("expected a dedicated {name} directory").into()),
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e.into()),
        _ => Ok(root),
    }
}

fn slot(id: &str) -> Option<usize> {
    let n: usize = id.strip_prefix("solution-")?.parse().ok()?;
    ((1..=MAX_SLOTS).contains(&n) && id == format!("solution-{n}")).then_some(n)
}

fn entries(root: &Path) -> Result<Vec<usize>, Fault> {
    let mut entries = Vec::new();
    if root.try_exists()? {
        for item in fs::read_dir(root)? {
            let name = item?.file_name();
            if let Some(n) = name
                .to_str()
                .and_then(|s| s.strip_suffix(".jsonl"))
                .and_then(slot)
            {
                entries.push(n);
            }
        }
    }
    entries.sort_unstable();
    Ok(entries)
}

pub(super) fn remember(s: &Session, args: Value) -> Result<Value, Fault> {
    let req: Solution = serde_json::from_value(args)?;
    if !valid_name(&req.title) {
        return Err("title must be a valid name of up to 128 bytes".into());
    }
    text(&req.solution, "solution", 4096)?;
    tags(&req.tags)?;
    if req.payload.as_ref().is_some_and(|p| !p.is_object()) {
        return Err("payload must be an object".into());
    }
    let header = Header {
        title: req.title,
        solution: req.solution,
        tags: req.tags,
        has_scene: req.include_scene,
        has_payload: req.payload.is_some(),
        source_revision: s.revision,
    };
    let mut bytes = serde_json::to_vec(&header)?;
    if bytes.len() + 1 > MAX_HEADER as usize {
        return Err("solution text and tags exceed 32 KiB".into());
    }
    bytes.push(b'\n');
    #[derive(Serialize)]
    struct Body {
        #[serde(skip_serializing_if = "Option::is_none")]
        payload: Option<Value>,
        #[serde(skip_serializing_if = "Option::is_none")]
        scene: Option<crate::model::Scene>,
    }
    let body = Body {
        payload: req.payload,
        scene: req.include_scene.then(|| s.scene()),
    };
    serde_json::to_writer(&mut bytes, &body)?;
    if bytes.len() as u64 > MAX_RECORD {
        return Err("solution exceeds 2 MiB. Save a smaller payload or omit includeScene".into());
    }
    let root = store("solutions-v1", true)?;
    let first = entries(&root)?.last().copied().unwrap_or(0) + 1;
    let mut file = tempfile::NamedTempFile::new_in(&root)?;
    file.write_all(&bytes)?;
    file.as_file().sync_data()?;
    for n in first..=MAX_SLOTS {
        let id = format!("solution-{n}");
        match file.persist_noclobber(root.join(format!("{id}.jsonl"))) {
            Ok(_) => {
                return Ok(json!({"id":id,"title":header.title,"tags":header.tags,
                "hasScene":header.has_scene,"hasPayload":header.has_payload}))
            }
            Err(e) if e.error.kind() == io::ErrorKind::AlreadyExists => file = e.file,
            Err(e) => return Err(e.error.into()),
        }
    }
    Err("solution store is full. Archive it or choose a new FETA_MEMORY_DIR".into())
}
