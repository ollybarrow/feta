use super::{json, nonempty, operations, tools, Connection, Mode, RpcError, Session, Value};

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Invocation {
    name: String,
    arguments: serde_json::Map<String, Value>,
}

impl Connection {
    pub(super) fn call(&self, s: &mut Session, mut params: Value) -> Result<Value, RpcError> {
        let args = params
            .as_object_mut()
            .and_then(|p| p.remove("arguments"))
            .unwrap_or_else(|| json!({}));
        let requested = nonempty(&params["name"])
            .filter(|_| args.is_object())
            .ok_or_else(|| RpcError::invalid("Expected a tool name and an arguments object"))?;
        // Resolve once. Only normal operations can be invoked through the
        // wrapper, and their real names determine image and file handling.
        let target;
        let (name, args) = match (self.mode, requested) {
            (Mode::Discover, "call_tool") => {
                let call: Invocation = serde_json::from_value(args).map_err(|_| {
                    RpcError::invalid("call_tool requires only name and an arguments object")
                })?;
                target = call.name;
                (target.as_str(), Value::Object(call.arguments))
            }
            (Mode::Discover, "check_update" | "discover_tools" | "tool_schema") => {
                (requested, args)
            }
            (Mode::Discover, _) => {
                return Err(RpcError::invalid(
                    "Use call_tool to run a discovered operation",
                ))
            }
            _ => (requested, args),
        };
        let result = if self.mode != Mode::Full && requested == "tool_schema" {
            tools::input_schema(&args).map_err(operations::Fault::from)
        } else {
            operations::run(s, name, args)
        };
        // structuredContent was added in June 2025. Keep metadata available
        // to legacy clients as JSON text without duplicating binary data.
        let structured = !matches!(self.version, Some("2024-11-05" | "2025-03-26"));
        let (mut data, failed) = match result {
            Ok(mut result) if matches!(name, "preview" | "render") => {
                let png = result
                    .get_mut("pngBase64")
                    .map(Value::take)
                    .ok_or_else(|| RpcError::new(-32603, "Could not encode preview".into()))?;
                return Ok(json!({"content":[{"type":"image","mimeType":"image/png","data":png}]}));
            }
            Ok(mut metadata)
                if metadata.get("dataBase64").is_some()
                    && metadata.get("mimeType").is_some()
                    && metadata.get("filename").is_some() =>
            {
                let blob = metadata
                    .as_object_mut()
                    .and_then(|m| m.remove("dataBase64"))
                    .ok_or_else(|| RpcError::new(-32603, "Could not encode export".into()))?;
                let filename = metadata["filename"]
                    .as_str()
                    .ok_or_else(|| RpcError::new(-32603, "Missing export filename".into()))?;
                let uri = format!("feta://exports/{}/{filename}", s.revision);
                let mut reply = json!({
                    "content":[{"type":"resource","resource":{"uri":uri,"mimeType":metadata["mimeType"]}}]
                });
                reply["content"][0]["resource"]["blob"] = blob;
                if structured {
                    reply["structuredContent"] = metadata;
                } else {
                    reply["content"]
                        .as_array_mut()
                        .unwrap()
                        .push(json!({"type":"text","text":metadata.to_string()}));
                }
                return Ok(reply);
            }
            Ok(result) => (result, false),
            Err(e) if e.code == "unknown_operation" => {
                return Err(RpcError::unknown(name, e.report));
            }
            Err(e) => (json!({"error":e,"revision":s.revision}), true),
        };
        // Reports may have one optional diagnostic image. Move it out before
        // serializing the text so clients receive its bytes exactly once.
        let image = match name {
            "transaction" | "visual_review" | "video_frame" if !failed => {
                data.as_object_mut().and_then(|m| m.remove("pngBase64"))
            }
            _ => None,
        };
        let mut content = vec![json!({"type":"text","text":data.to_string()})];
        if let Some(png) = image {
            content.push(json!({"type":"image","mimeType":"image/png","data":png}));
        }
        let mut reply = json!({"isError":failed});
        reply["content"] = Value::Array(content);
        if structured {
            reply["structuredContent"] = data;
        }
        Ok(reply)
    }
}
