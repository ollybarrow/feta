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
