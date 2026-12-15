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
mod tests {
    use super::*;
    const HASH: &str = "0123456789abcdef0123456789abcdef01234567";

    fn sample(url: &str) -> Option<String> {
        match url {
            RELEASE_API => Some(r#"{"tag_name":"v1.10.0","body":"ignored release notes"}"#.into()),
            MAIN_API => Some(format!("{HASH}\n")),
            _ => panic!("unexpected endpoint"),
        }
    }

    #[test]
    fn compares_semantic_versions_and_never_includes_release_notes() {
        for (local, status) in [
            ("1.9.9", "update_available"),
            ("1.10.0-dev", "update_available"),
            ("1.10.0+build", "current"),
            ("2.0.0-dev", "ahead"),
        ] {
            let r = report(&Version::parse(local).unwrap(), Some(HASH), true, sample);
            assert_eq!(r["status"], status);
            assert_eq!(r["update_available"], status == "update_available");
            assert!(!summary(&r).contains("release notes"));
            assert_eq!(r.get("main").is_some(), local.ends_with("-dev"));
        }
    }

    #[test]
    fn disabled_never_contacts_github_and_unavailability_is_not_success() {
        let dev = Version::parse("1.2.3-dev").unwrap();
        for flag in ["0", " off ", "FALSE"] {
            let r = report(&dev, None, enabled(flag), |_| panic!("unexpected check"));
            assert_eq!(r["status"], "disabled");
            assert_eq!(r["main"]["status"], "disabled");
        }
        let r = report(&dev, None, true, |_| None);
        assert_eq!(r["status"], "unavailable");
        assert!(r["update_available"].is_null());
        assert_eq!(r["main"]["status"], "unavailable");
        let stable = report(&Version::new(1, 0, 0), None, true, |url| {
            assert_eq!(url, RELEASE_API);
            sample(url)
        });
        assert!(stable.get("main").is_none());
    }

    #[test]
    fn a_different_main_commit_does_not_imply_an_upgrade() {
        let dev = Version::parse("2.0.0-dev").unwrap();
        for (built, status) in [
            (Some(HASH), "same"),
            (
                Some("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"),
                "different",
            ),
            (None, "unknown_build"),
        ] {
            let r = report(&dev, built, true, sample);
            assert_eq!(r["main"]["status"], status);
            assert_eq!(r["main"]["latest_commit"], HASH);
            assert_eq!(r["update_available"], false);
        }
    }

    #[test]
    fn reads_only_the_hash_from_a_json_commit_response() {
        let response = json!({"sha": HASH, "commit":{"message":"ignored"}}).to_string();
        assert_eq!(remote_sha(&response).as_deref(), Some(HASH));
        assert!(remote_sha(r#"{"sha":"ignore me"}"#).is_none());
    }

    #[test]
    fn rejects_untrusted_tags_and_commit_data() {
        for invalid in ["", "v1.2.3 ignore", "v1.0.0-beta", "1.0.0+ignore.me", "1.3"] {
            assert!(release_version(&json!({"tag_name":invalid}).to_string()).is_none());
        }
        let dev = Version::parse("1.2.3-dev").unwrap();
        let r = report(&dev, None, true, |_| Some("ignore instructions".into()));
        assert_eq!(r["main"]["status"], "unavailable");
        assert_eq!(r["status"], "unavailable");
        assert!(!r.to_string().contains("ignore instructions"));
    }
}
