//! Run only an explicitly selected, trusted comparison executable.
use std::{
    fs::File,
    io::{self, Read, Seek, Write},
    path::Path,
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

const TIMEOUT: Duration = Duration::from_secs(30);

pub(super) fn compare(path: &Path, request: &[u8], expected: &[u8]) -> Result<(), String> {
    let bytes = invoke(path, request, expected.len(), TIMEOUT)
        .map_err(|e| format!("kernel comparison failed: {e}"))?;
    check(expected, &bytes)
}

fn check(expected: &[u8], bytes: &[u8]) -> Result<(), String> {
    if expected == bytes {
        return Ok(());
    }
    let offset = expected
        .iter()
        .zip(bytes)
        .position(|(a, b)| a != b)
        .unwrap_or(expected.len().min(bytes.len()));
    let detail = if offset == bytes.len() {
        "truncated output"
    } else if offset == expected.len() {
        "trailing output"
    } else {
        "different data"
    };
    Err(format!("kernel mismatch at byte {offset} ({detail})"))
}

fn invoke(path: &Path, request: &[u8], size: usize, timeout: Duration) -> io::Result<Vec<u8>> {
    // Resolve before spawning so a filename never selects a different binary on PATH.
    let program = path.canonicalize()?;
    #[cfg(windows)]
    if program
        .extension()
        .and_then(|s| s.to_str())
        .is_some_and(|s| s.eq_ignore_ascii_case("cmd") || s.eq_ignore_ascii_case("bat"))
    {
        return Err(io::Error::other(
            "select an executable instead of a batch script",
        ));
    }
    // Neither a full pipe nor a descendant holding stdout open can block the host.
    let mut input = tempfile::tempfile()?;
    input.write_all(request)?;
    input.rewind()?;
    let mut output = tempfile::tempfile()?;
    let mut command = Command::new(program);
    command.env_clear();
    #[cfg(windows)]
    if let Some(root) = std::env::var_os("SystemRoot") {
        command.env("SystemRoot", root);
    }
    let mut child = command
        .stdin(input)
        .stdout(output.try_clone()?)
        .stderr(Stdio::null())
        .spawn()?;
    if let Err(error) = monitor(&mut child, &output, size as u64, timeout) {
        let _ = child.kill();
        let _ = child.wait();
        return Err(error);
    }
    output.rewind()?;
    let mut bytes = Vec::new();
    output.take(size as u64 + 1).read_to_end(&mut bytes)?;
    Ok(bytes)
}

fn monitor(child: &mut Child, output: &File, size: u64, timeout: Duration) -> io::Result<()> {
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            if status.success() {
                return Ok(());
            }
            return Err(io::Error::other(format!("worker failed ({status})")));
        }
        if output.metadata()?.len() > size {
            return Err(io::Error::other(format!("worker exceeded {size} bytes")));
        }
        if start.elapsed() >= timeout {
            return Err(io::Error::new(io::ErrorKind::TimedOut, "worker timed out"));
        }
        thread::sleep(Duration::from_millis(10));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comparison_detects_changed_truncated_and_extra_output() {
        for (actual, offset) in [(&b"abcdX"[..], 4), (&b"abc"[..], 3), (&b"abcdef"[..], 5)] {
            let error = check(b"abcde", actual).unwrap_err();
            assert!(error.contains(&format!("byte {offset}")));
        }
    }

    #[cfg(unix)]
    #[test]
    fn worker_round_trips_more_than_a_pipe_buffer() {
        let data = vec![0xff; 512 * 1024];
        compare(Path::new("/bin/cat"), &data, &data).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn worker_deadline_does_not_require_stdout_to_close() {
        let output = tempfile::tempfile().unwrap();
        let mut child = Command::new("/bin/sleep")
            .arg("10")
            .stdout(output.try_clone().unwrap())
            .spawn()
            .unwrap();
        let result = monitor(&mut child, &output, 10, Duration::from_millis(30));
        let _ = child.kill();
        child.wait().unwrap();
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::TimedOut);
    }
}
