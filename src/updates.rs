//! Read-only GitHub version checks for new conversations. Neither the prompt
//! nor the checkout contents are sent. Keep GitHub prose out of MCP instructions.
use semver::Version;
use serde_json::{json, Value};
use std::{
    cmp::Ordering,
    env,
    io::{Read, Seek},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

const RELEASE_API: &str = "https://api.github.com/repos/ollybarrow/feta/releases/latest";
const MAIN_API: &str = "https://api.github.com/repos/ollybarrow/feta/commits/main";
const RELEASE_URL: &str = "https://github.com/ollybarrow/feta/releases/latest";
const MAIN_URL: &str = "https://github.com/ollybarrow/feta/tree/main";
const MAX_BYTES: u64 = 1 << 20;

fn enabled(setting: &str) -> bool {
    !matches!(
        setting.trim().to_ascii_lowercase().as_str(),
        "0" | "false" | "off"
    )
}

// curl's first option disables .curlrc. Never prompt, follow redirects, send
// credentials or read user input. A tempfile avoids hanging on pipe EOF if a
// process inherits stdout. Also bound wall time for a stalled DNS resolver.
fn fetch(url: &str) -> Option<String> {
    let accept = if url == MAIN_API {
        "Accept: application/vnd.github.sha"
    } else {
        "Accept: application/vnd.github+json"
    };
    let mut output = tempfile::tempfile().ok()?;
    let mut child = Command::new("curl")
        .args([
            "-q",
            "--silent",
            "--fail",
            "--proto",
            "=https",
            "--max-time",
            "2",
            "--connect-timeout",
            "1",
            "--max-filesize",
            "1048576",
            "--user-agent",
            "feta-update-check",
            "--header",
            accept,
            url,
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(output.try_clone().ok()?)
        .spawn()
        .ok()?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(Some(_)) => return None,
            Ok(None) if start.elapsed() < Duration::from_millis(2100) => {
                thread::sleep(Duration::from_millis(20));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    output.rewind().ok()?;
    let mut bytes = String::new();
    output.take(MAX_BYTES + 1).read_to_string(&mut bytes).ok()?;
    (bytes.len() as u64 <= MAX_BYTES).then_some(bytes)
}

fn release_version(bytes: &str) -> Option<Version> {
    let release: Value = serde_json::from_str(bytes).ok()?;
    if release["draft"] == true || release["prerelease"] == true {
        return None;
    }
    let tag = release["tag_name"].as_str()?;
    // Only stable numeric versions can enter an agent's context.
    let version = Version::parse(tag.strip_prefix('v').unwrap_or(tag)).ok()?;
    (version.pre.is_empty() && version.build.is_empty()).then_some(version)
}

fn sha(value: &str) -> Option<&str> {
    let s = value.trim();
    (s.len() == 40 && s.bytes().all(|c| c.is_ascii_hexdigit())).then_some(s)
}

fn remote_sha(response: &str) -> Option<String> {
    // Some API proxies serve the regular JSON commit representation even
    // when the client requests the SHA-only media type.
    if let Some(hash) = sha(response) {
        return Some(hash.to_owned());
    }
    let obj: Value = serde_json::from_str(response).ok()?;
    sha(obj["sha"].as_str()?).map(str::to_owned)
}

fn report(
    current: &Version,
    built: Option<&str>,
    active: bool,
    get: fn(&str) -> Option<String>,
) -> Value {
    let development = !current.pre.is_empty();
    let main = (active && development)
        .then(|| thread::Builder::new().spawn(move || get(MAIN_API)).ok())
        .flatten();
    let latest = active
        .then(|| get(RELEASE_API))
        .flatten()
        .as_deref()
        .and_then(release_version);
    let status = match &latest {
        Some(v) => match current.cmp_precedence(v) {
            Ordering::Less => "update_available",
            Ordering::Equal => "current",
            Ordering::Greater => "ahead",
        },
        None if active => "unavailable",
        None => "disabled",
    };
    let mut result = json!({
        "status":status, "current_version":current.to_string(),
        "latest_version":latest.as_ref().map(ToString::to_string),
        "update_available":latest.map(|_|status=="update_available"),
        "release_url":RELEASE_URL
    });
    if development {
        let raw = main.and_then(|t| t.join().ok()).flatten();
        let head = raw.as_deref().and_then(remote_sha);
        let state = match (built, head.as_deref()) {
            _ if !active => "disabled",
            (_, None) => "unavailable",
            (None, _) => "unknown_build",
            (Some(local), Some(remote)) if local.eq_ignore_ascii_case(remote) => "same",
            _ => "different",
        };
        // A fork or local commit may be ahead of main. A hash mismatch alone
        // cannot establish which version is newer.
        result["main"] = json!({
            "status":state, "built_commit":built, "latest_commit":head, "url": MAIN_URL
        });
    }
    result
}

/// Check the latest stable release and, for development builds, GitHub main.
/// Missing curl, timeouts and rate limits are ordinary unavailable results.
pub fn check() -> Value {
    let current = Version::parse(env!("CARGO_PKG_VERSION")).expect("Cargo package version");
    let built = option_env!("FETA_BUILD_COMMIT").and_then(sha);
    let active = enabled(&env::var("FETA_UPDATE_CHECK").unwrap_or_default());
    report(&current, built, active, fetch)
}

/// Only static strings and canonical numeric versions reach MCP instructions.
pub fn summary(result: &Value) -> String {
    let mut text = match result["status"].as_str() {
        Some("disabled") => return "Feta update checks are disabled.".into(),
        Some("update_available") => {
            let Some(v) = result["latest_version"]
                .as_str()
                .and_then(|s| Version::parse(s).ok())
                .filter(|v| v.pre.is_empty() && v.build.is_empty())
            else {
                return "Feta release check unavailable.".into();
            };
            format!("Feta {v} is available at {RELEASE_URL}.")
        }
        Some("current" | "ahead") => "No newer stable Feta release found.".into(),
        _ => "Feta release check unavailable.".into(),
    };
    match result["main"]["status"].as_str() {
        Some("same") => text.push_str(" The build commit matches GitHub main."),
        Some("different") => text.push_str(" The build commit differs from GitHub main. Check the revision history before updating."),
        Some("unknown_build") => text.push_str(" The local build commit is unknown."),
        Some("unavailable") => text.push_str(" GitHub main check unavailable."),
        _ => {}
    }
    text
}

#[cfg(test)]
mod tests;
