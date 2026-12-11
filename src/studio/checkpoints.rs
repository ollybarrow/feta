use feta::operations::Fault;
use std::{
    fs::{self, File},
    io::{self, Read},
    path::{Path, PathBuf},
};

/// Expose a portable input to agent-authored scripts. Keep the trusted review copy outside
/// the author's workspace, and only communicate the project-relative filename to the agent.
pub(super) fn stage(source: &Path, previous: &Path) -> Result<PathBuf, Fault> {
    let dir = source.join(".studio-inputs");
    if !fs::symlink_metadata(&dir)?.is_dir() {
        return Err("expected .studio-inputs directory".into());
    }
    let round = previous
        .parent()
        .and_then(Path::file_name)
        .ok_or("missing input round")?;
    let relative = Path::new(".studio-inputs")
        .join(round)
        .with_extension("glb");
    let mut temp = tempfile::NamedTempFile::new_in(dir)?;
    io::copy(&mut File::open(previous)?, temp.as_file_mut())?;
    temp.persist(source.join(&relative)).map_err(|e| e.error)?;
    Ok(relative)
}

pub(super) fn identical(left: &Path, right: &Path) -> Result<bool, Fault> {
    let (mut first, mut second) = (File::open(left)?, File::open(right)?);
    let mut left = first.metadata()?.len();
    if left != second.metadata()?.len() {
        return Ok(false);
    }
    let mut a = [0u8; 16_384];
    let mut b = [0u8; 16_384];
    while left != 0 {
        let n = left.min(a.len() as u64) as usize;
        first.read_exact(&mut a[..n])?;
        second.read_exact(&mut b[..n])?;
        if a[..n] != b[..n] {
            return Ok(false);
        }
        left -= n as u64;
    }
    Ok(true)
}
