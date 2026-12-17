use serde_json::Value;

// Claude's streaming mode includes assistant text and tool events. Only a
// terminal result can be used as a planner response or review decision.
pub fn claude_result(bytes: &[u8]) -> Result<String, String> {
    let mut result = None;
    for line in bytes
        .split(|c| *c == b'\n')
        .filter(|s| !s.iter().all(u8::is_ascii_whitespace))
    {
        let event: Value =
            serde_json::from_slice(line).map_err(|_| "invalid Claude Code JSON response")?;
        if event["type"] == "result" && result.replace(event).is_some() {
            return Err("multiple Claude Code results".into());
        }
    }
    let event = result.ok_or("missing Claude Code result")?;
    if event["is_error"] == true || event["subtype"].as_str().is_some_and(|s| s != "success") {
        let message = event["result"]
            .as_str()
            .or_else(|| event["errors"][0].as_str())
            .unwrap_or("check CLI authentication and model access");
        return Err(format!(
            "Claude Code reported an error: {}",
            message.chars().take(640).collect::<String>()
        ));
    }
    let s = event["result"]
        .as_str()
        .ok_or("expected a Claude Code text result")?
        .trim();
    let body = if let Some((line, rest)) = s.split_once('\n') {
        if matches!(line.trim(), "```json" | "```") {
            rest.strip_suffix("```").map(str::trim).unwrap_or(s)
        } else {
            s
        }
    } else {
        s
    };
    Ok(body.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn claude_only_accepts_final_results() {
        let result = br#"{"type":"result","result":"```json\n{}\n```","is_error":false}"#;
        assert_eq!(claude_result(result).unwrap(), "{}");
        for input in [
            r#"{"type":"assistant","result":"draft"}"#,
            r#"{"type":"result","is_error":true,"result":"not signed in"}"#,
            r#"{"type":"result","subtype":"error_max_turns","result":"truncated"}"#,
            "not json",
            "",
        ] {
            assert!(claude_result(input.as_bytes()).is_err());
        }
        assert!(claude_result(&[result.as_slice(), result].join(&b'\n')).is_err());
    }
}
