use super::{advice, catalog, json, protocol, read_scene, Session, Value};

// A reproducible edit is either a hex colour or one centre vector. Retain
// the whole patch only if every field is understood and bounded.
fn simple_patch(patch: &Value) -> bool {
    let Some(fields) = patch.as_object() else {
        return false;
    };
    if let Some(color) = patch["color"].as_str() {
        return fields.len() == 1 && crate::model::parse_color(Some(color)).is_ok();
    }
    let valid_unit = match patch.get("unit") {
        Some(unit) => fields.len() == 2 && matches!(unit.as_str(), Some("mm" | "cm" | "in" | "m")),
        None => fields.len() == 1,
    };
    valid_unit
        && patch["shape"].as_object().is_some_and(|v| v.len() == 1)
        && patch["shape"]["center"]
            .as_array()
            .is_some_and(|v| v.len() == 3 && v.iter().all(Value::is_number))
}

/// Keep only bounded metadata before dispatch consumes the request. Never
/// clone entire scenes, reference images, workflow inputs, paths or prompts.
pub(in crate::operations) fn capture(op: &str, args: &Value) -> Value {
    let text = |key: &str| args[key].as_str().filter(|s| s.len() <= 128);
    match op {
        "discover_tools" => json!(text("name")),
        "save_project" => json!(text("project")),
        "check_scale" => json!({"name":text("part")}),
        "edit" | "remove" | "inspect" => {
            let mut saved = json!({"name":text("name")});
            if op == "edit" && args["ifRevision"].is_u64() && simple_patch(&args["changes"]) {
                saved["changes"] = args["changes"].clone();
                saved["ifRevision"] = args["ifRevision"].clone();
            }
            saved
        }
        "visual_review"
            if args.as_object().is_some_and(|a| {
                a.keys()
                    .all(|key| matches!(key.as_str(), "view" | "size" | "ifRevision" | "images"))
            }) =>
        {
            if args.get("view").is_some() && text("view").is_none()
                || args.get("size").is_some_and(|n| !n.is_i64())
                || args.get("images").is_some_and(|v| !v.is_boolean())
                || args.get("ifRevision").is_some_and(|v| !v.is_u64())
            {
                return Value::Null;
            }
            args.clone()
        }
        _ => Value::Null,
    }
}

pub(super) fn unique<'a>(name: &str, choices: impl Iterator<Item = &'a str>) -> Option<&'a str> {
    if name.is_empty() || name.len() > 128 || !name.is_ascii() {
        return None;
    }
    let key = name.to_ascii_lowercase();
    let mut matches = choices.filter(|v| {
        v.is_ascii() && catalog::near(key.as_bytes(), v.to_ascii_lowercase().as_bytes())
    });
    match (matches.next(), matches.next()) {
        (Some(one), None) => Some(one),
        _ => None,
    }
}

pub(super) fn part(s: &Session, context: &Value) -> Value {
    let mut hint = read_scene(
        s,
        "unknown_part",
        "Review the loaded parts and confirm the intended name.",
    );
    let meshes = s.meshes();
    let Some(name) = unique(
        context["name"].as_str().unwrap_or_default(),
        meshes.iter().map(|m| m.name.as_str()),
    ) else {
        return hint;
    };
    hint["suggestedPart"] = json!(name);
    hint["nextCall"]["args"]["parts"] = json!([name]);
    let has_center = s.part(name).is_some_and(|part| {
        matches!(
            part.shape,
            crate::model::Shape::Box { .. } | crate::model::Shape::Ellipsoid { .. }
        )
    });
    if context["ifRevision"] == s.revision
        && (context["changes"]["color"].is_string() || has_center)
    {
        hint["dryRun"] = json!({"op":"transaction","args":{"ifRevision":s.revision,"dryRun":true,
            "steps":[{"op":"edit","args":{"name":name,"changes":context["changes"]}}]}});
    }
    hint
}

/// A plain diagnostic view can be corrected without removing checks,
/// selections or alignment constraints. Richer requests get schema guidance.
pub(super) fn view(s: &Session, context: &Value) -> Option<Value> {
    if !context.is_object() || s.meshes().is_empty() {
        return None;
    }
    let schema = &protocol::descriptor("visual_review")?["inputSchema"]["properties"];
    let mut args = context.clone();
    if let Some(name) = context["view"].as_str() {
        let choices = schema["view"]["enum"].as_array()?;
        if !choices.contains(&context["view"]) {
            args["view"] = json!(unique(name, choices.iter().filter_map(Value::as_str))?);
        }
    }
    if let Some(size) = context["size"].as_i64() {
        let bounds = &schema["size"];
        args["size"] = json!(size.clamp(bounds["minimum"].as_i64()?, bounds["maximum"].as_i64()?));
    }
    if &args == context {
        return None;
    }
    args["ifRevision"] = json!(s.revision);
    Some(advice(
        "visual_settings",
        "Review the suggested view and size. Use the new frame when picking pixels.",
        "visual_review",
        args,
    ))
}
