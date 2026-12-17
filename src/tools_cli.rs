//! Search the same catalogue as MCP and JSON Lines without invoking any matches.
use feta::{
    operations::{self, Fault},
    session::Session,
};
use serde_json::{json, Map, Value};

const HELP: &str = r#"feta tools [QUERY...] [--group GROUP] [--limit N] [--offset N] [--details] [--literal]
feta tools [QUERY...] [--group GROUP] [--summary] [--literal]
feta tools --name NAME

Browse by group or search in plain English. A search returns up to 5 matches
by default. Set --limit 1–100 and pass nextOffset to --offset for another page.
Use --details for descriptions and required inputs, --summary for counts,
--literal for substring search, or --name for one full tool definition.

feta tools take this speaker apart --details
feta tools --name plan_disassembly"#;

fn arguments(args: &[String]) -> Result<Value, Fault> {
    let mut fields = Map::new();
    let mut words = Vec::new();
    let mut tokens = args.iter();
    while let Some(token) = tokens.next() {
        let Some(key) = token.strip_prefix("--") else {
            if token.starts_with('-') || token.trim().is_empty() {
                return Err(format!("invalid query word {token:?}\n{HELP}").into());
            }
            words.push(token.as_str());
            continue;
        };
        let (field, value) = match key {
            "details" | "summary" => (key, json!(true)),
            "literal" => ("mode", json!("literal")),
            "group" | "name" | "limit" | "offset" => {
                let value = tokens
                    .next()
                    .filter(|v| !v.starts_with('-') && !v.trim().is_empty())
                    .ok_or_else(|| format!("{token} requires a value"))?;
                if matches!(key, "limit" | "offset") {
                    let number = value
                        .parse::<u64>()
                        .map_err(|_| format!("{token} expects a non-negative integer"))?;
                    (key, json!(number))
                } else {
                    (key, json!(value))
                }
            }
            _ => return Err(format!("unknown tools option {token:?}\n{HELP}").into()),
        };
        if fields.insert(field.into(), value).is_some() {
            return Err(format!("duplicate tools option {token}").into());
        }
    }
    if fields.contains_key("name") && (fields.len() != 1 || !words.is_empty()) {
        return Err("use --name alone to get a tool definition".into());
    }
    if !words.is_empty() {
        fields.insert("query".into(), json!(words.join(" ")));
        if !fields.contains_key("summary") {
            fields.entry("limit").or_insert(json!(5));
        }
    } else if fields.contains_key("mode") {
        return Err("--literal requires a query".into());
    }
    Ok(Value::Object(fields))
}

pub fn run(args: &[String]) -> Result<Value, Fault> {
    if args == ["--help"] || args == ["-h"] {
        return Ok(json!({"usage": HELP}));
    }
    operations::run(&mut Session::default(), "discover_tools", arguments(args)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(text: &str) -> Vec<String> {
        text.split_whitespace().map(str::to_owned).collect()
    }

    #[test]
    fn query_defaults_do_not_limit_browsing_or_summary() {
        assert_eq!(arguments(&[]).unwrap(), json!({}));
        assert_eq!(
            arguments(&args("take this --details apart")).unwrap(),
            json!({"query":"take this apart","details":true,"limit":5})
        );
        assert_eq!(
            arguments(&args(
                "--group cad --literal solve sketch --limit 2 --offset 1"
            ))
            .unwrap(),
            json!({"group":"cad","mode":"literal","query":"solve sketch","limit":2,"offset":1})
        );
        assert_eq!(
            arguments(&args("hinge --summary")).unwrap(),
            json!({"summary":true,"query":"hinge"})
        );
    }

    #[test]
    fn rejects_ambiguous_or_invalid_commands() {
        for text in [
            "--limit",
            "--group --name inspect",
            "--group a --group b",
            "--details --details",
            "--name inspect more",
            "--literal",
            "--offset -1",
            "--limit 0",
            "--summary --details",
            "--summary --limit 1",
            "--limit one",
            "--unknown",
        ] {
            assert!(run(&args(text)).is_err(), "{text}");
        }
    }
}
