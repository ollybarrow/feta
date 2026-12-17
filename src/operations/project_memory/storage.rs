//! Only complete, immutable revisions become visible. Two writers based on
//! the same revision compete for the same file without a check-then-replace.
use super::{Fault, Project, MAX_REVISIONS};
use crate::operations::intelligence::memory::store;
use serde_json::json;
use std::{
    fs,
    io::{self, Read, Write},
    path::PathBuf,
};

const ROOT: &str = "projects-v1";
const MAX_RECORD: u64 = 2 << 20;
const MAX_PROJECTS: usize = 256;

fn valid_id(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && id.as_bytes()[0].is_ascii_alphanumeric()
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'_'))
}

fn directory(id: &str, create: bool) -> Result<PathBuf, Fault> {
    if !valid_id(id) {
        return Err("use a project name of 1 to 64 lowercase ASCII letters, digits, hyphens or underscores, starting with a letter or digit".into());
    }
    let dir = store(ROOT, create)?.join(format!("project-{id}"));
    if create {
        match fs::create_dir(&dir) {
            Err(e) if e.kind() != io::ErrorKind::AlreadyExists => return Err(e.into()),
            _ => (),
        }
    }
    match dir.symlink_metadata() {
        Ok(m) if !m.is_dir() => Err("expected a dedicated project directory".into()),
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e.into()),
        _ => Ok(dir),
    }
}

pub(super) fn names() -> Result<Vec<String>, Fault> {
    let root = store(ROOT, false)?;
    let mut names = Vec::new();
    if root.try_exists()? {
        for item in fs::read_dir(root)? {
            let name = item?.file_name();
            if let Some(id) = name
                .to_str()
                .and_then(|s| s.strip_prefix("project-"))
                .filter(|id| valid_id(id))
            {
                names.push(id.to_owned());
            }
        }
    }
    names.sort_unstable();
    Ok(names)
}

pub(super) fn latest(id: &str) -> Result<u64, Fault> {
    let dir = directory(id, false)?;
    let mut latest = 0;
    if dir.try_exists()? {
        for item in fs::read_dir(dir)? {
            let name = item?.file_name();
            let Some(token) = name.to_str().and_then(|s| s.strip_suffix(".json")) else {
                continue;
            };
            let revision: u64 = token.parse().map_err(|_| "invalid project revision file")?;
            if !(1..=MAX_REVISIONS).contains(&revision) || token != revision.to_string() {
                return Err("invalid project revision file".into());
            }
            latest = latest.max(revision);
        }
    }
    Ok(latest)
}

pub(super) fn read(id: &str, revision: u64) -> Result<Project, Fault> {
    let path = directory(id, false)?.join(format!("{revision}.json"));
    let meta = path.symlink_metadata()?;
    if !meta.is_file() || meta.len() > MAX_RECORD {
        return Err("expected a regular project file up to 2 MiB".into());
    }
    let mut bytes = Vec::new();
    fs::File::open(path)?
        .take(MAX_RECORD + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_RECORD {
        return Err("project file exceeds 2 MiB".into());
    }
    let record: Project = serde_json::from_slice(&bytes)?;
    if record.project != id || record.project_revision != revision {
        return Err("invalid project identity or revision".into());
    }
    record.validate()?;
    Ok(record)
}

pub(super) fn conflict(current: u64) -> Fault {
    Fault {
        code: "project_revision_conflict".into(),
        message: format!("current project revision is {current}. Review it with resume_project before saving with ifProjectRevision"),
        report: Some(json!({"projectRevision":current})),
    }
}

pub(super) fn publish(record: &Project) -> Result<(), Fault> {
    let bytes = serde_json::to_vec(record)?;
    if bytes.len() as u64 > MAX_RECORD {
        return Err("project exceeds 2 MiB. Save a smaller workflow or omit the scene".into());
    }
    if record.project_revision == 1 && names()?.len() >= MAX_PROJECTS {
        return Err("project store is full. Archive it or choose a new FETA_MEMORY_DIR".into());
    }
    let dir = directory(&record.project, true)?;
    let path = dir.join(format!("{}.json", record.project_revision));
    let mut temp = tempfile::NamedTempFile::new_in(dir)?;
    temp.write_all(&bytes)?;
    temp.as_file().sync_data()?;
    match temp.persist_noclobber(path) {
        Ok(_) => Ok(()),
        Err(e) if e.error.kind() == io::ErrorKind::AlreadyExists => {
            Err(conflict(latest(&record.project)?))
        }
        Err(e) => Err(e.error.into()),
    }
}
