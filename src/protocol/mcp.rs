use super::{tools, Mode};
use crate::{operations, session::Session};
use serde_json::{json, Value};

const LATEST: &str = "2025-11-25";
const SUPPORTED: &[&str] = &[LATEST, "2025-06-18", "2025-03-26", "2024-11-05"];

const INSTRUCTIONS: &str = "One editable scene per connection. Find operations and input schemas with discover_tools. Pass explicit CAD designs in millimetres between calls. Use transaction for atomic scene edits and undo or redo for recent changes. Scene lengths default to metres, Y up. Set unit on scenes or parts for mm, cm or in. Check dimensions with check_scale. Use plan_design and run_workflow to stage checks. Save named projects only on request with save_project. Inspect resume_project data before loading it. Engineering plans use mm. Start with put for one part or load for a whole scene. Inspect before editing and supply ifRevision to guard changes. Preview before export. Use export with format to receive a file, or path for a shared filesystem. GLB defaults to Packed. Save JSON for later editing. Set dir on engineering tools for files and a small summary. Otherwise load the returned scene to adopt the result.";

#[derive(Default)]
pub(super) struct Connection {
    mode: Mode,
    version: Option<&'static str>,
    initialized: bool,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Invocation {
    name: String,
    arguments: serde_json::Map<String, Value>,
}

struct RpcError(i32, String);

impl RpcError {
    fn invalid(message: impl Into<String>) -> Self {
        Self(-32602, message.into())
    }

    fn reply(&self, id: &Value) -> Value {
        json!({"jsonrpc":"2.0","id":id,"error":{"code":self.0,"message":self.1}})
    }
}

fn nonempty(value: &Value) -> Option<&str> {
    value.as_str().filter(|s| !s.is_empty())
}

impl Connection {
    pub(super) fn new(mode: Mode) -> Self {
        Self {
            mode,
            ..Self::default()
        }
    }

    pub(super) fn handle(
        &mut self,
        session: &mut Session,
        request: Result<Value, serde_json::Error>,
    ) -> Option<Value> {
        match request {
            // Only the March 2025 revision supports JSON-RPC batches. Execute
            // in order on this session, leaving notifications out of the reply.
            Ok(Value::Array(messages))
                if self.initialized
                    && self.version == Some("2025-03-26")
                    && !messages.is_empty() =>
            {
                // Bound buffered output for repeated large exports.
                if messages.len() > 64 {
                    return Some(
                        RpcError::invalid("At most 64 messages per batch").reply(&Value::Null),
                    );
                }
                let mut replies = Vec::new();
                let mut remaining = 8 * super::MAX_INPUT;
                for message in messages {
                    if remaining == 0 {
                        if let Some(id) = message.get("id") {
                            replies.push(
                                RpcError(
                                    -32000,
                                    "Batch response limit reached. Retry separately.".into(),
                                )
                                .reply(id),
                            );
                        }
                    } else if let Some(reply) = self.single(session, Ok(message)) {
                        remaining = remaining.saturating_sub(reply.to_string().len());
                        replies.push(reply);
                    }
                }
                (!replies.is_empty()).then_some(Value::Array(replies))
            }
            single => self.single(session, single),
        }
    }

    fn single(
        &mut self,
        session: &mut Session,
        request: Result<Value, serde_json::Error>,
    ) -> Option<Value> {
        let mut request = match request {
            Ok(Value::Object(object)) => object,
            Err(e) if !e.is_data() => {
                return Some(RpcError(-32700, "Parse error".into()).reply(&Value::Null));
            }
            _ => return Some(RpcError(-32600, "Invalid request".into()).reply(&Value::Null)),
        };
        let id = request.remove("id");
        let params = request.remove("params");
        if id
            .as_ref()
            .is_some_and(|v| !v.is_string() && !v.is_number())
        {
            return Some(RpcError(-32600, "Invalid request ID".into()).reply(&Value::Null));
        }
        let method = request.get("method").and_then(nonempty);
        if request.get("jsonrpc") != Some(&json!("2.0")) || method.is_none() {
            return Some(
                RpcError(-32600, "Expected a JSON-RPC 2.0 request".into())
                    .reply(id.as_ref().unwrap_or(&Value::Null)),
            );
        }
        let method = method.unwrap_or_default();
        let valid_params = params.as_ref().is_none_or(Value::is_object);
        let Some(id) = id else {
            if method == "notifications/initialized" && self.version.is_some() && valid_params {
                self.initialized = true;
            }
            return None;
        };
        let reply = if valid_params {
            self.dispatch(session, method, params.unwrap_or(Value::Null))
        } else {
            Err(RpcError::invalid("Request parameters must be an object"))
        };
        Some(match reply {
            Ok(result) => {
                let mut reply = json!({"jsonrpc":"2.0","id":id});
                reply["result"] = result;
                reply
            }
            Err(err) => err.reply(&id),
        })
    }

    fn dispatch(&mut self, s: &mut Session, method: &str, p: Value) -> Result<Value, RpcError> {
        match method {
            "initialize" => self.initialize(&p),
            "ping" => Ok(json!({})),
            _ if !self.initialized => {
                Err(RpcError(-32002, "Complete MCP initialization first".into()))
            }
            "tools/list" => {
                if p.get("cursor")
                    .is_some_and(|v| !v.is_null() && v.as_str() != Some(""))
                {
                    return Err(RpcError::invalid("Unknown pagination cursor"));
                }
                Ok(
                    json!({"tools":tools::descriptors(self.mode, self.version != Some("2024-11-05"))}),
                )
            }
            "tools/call" => self.call(s, p),
            _ => Err(RpcError(-32601, format!("Unknown method: {method}"))),
        }
    }

    fn initialize(&mut self, p: &Value) -> Result<Value, RpcError> {
        if self.version.is_some() {
            return Err(RpcError(-32600, "Connection already initialized".into()));
        }
        if nonempty(&p["protocolVersion"]).is_none()
            || !p["capabilities"].is_object()
            || nonempty(&p["clientInfo"]["name"]).is_none()
            || nonempty(&p["clientInfo"]["version"]).is_none()
        {
            return Err(RpcError::invalid(
                "Expected protocolVersion, capabilities and clientInfo with name and version",
            ));
        }
        let version = SUPPORTED
            .iter()
            .copied()
            .find(|v| p["protocolVersion"] == *v)
            .unwrap_or(LATEST);
        self.version = Some(version);
        let mut instructions = String::from(INSTRUCTIONS);
        if self.mode == Mode::Discover {
            instructions.push_str(" In discovery mode start with discover_tools({summary:true}) or search with a plain English query, details and limit. Read ranked names first. Get tool_schema({name}), then use call_tool({name, arguments}) for operations. Check the operation and arguments before approving each call, including any file paths and worker requests.");
        } else if self.mode == Mode::Compact {
            instructions
                .push_str(" Use tool_schema with the operation name to get its full input schema.");
        }
        instructions.push_str(" On a persistent connection, call check_update at the beginning of each new Feta chat. Report available updates to the user. Never install an update automatically.");
        #[cfg(not(test))]
        {
            instructions.push(' ');
            instructions.push_str(&crate::updates::summary(&crate::updates::check()));
        }
        Ok(json!({
            "protocolVersion":version,"serverInfo":{"name":"feta","version":env!("CARGO_PKG_VERSION")},
            "capabilities":{"tools":{}},
            "instructions":instructions
        }))
    }

    fn call(&self, s: &mut Session, mut params: Value) -> Result<Value, RpcError> {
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
        let (data, failed) = match result {
            Ok(mut result) if name == "transaction" && result.get("pngBase64").is_some() => {
                let data = result.as_object_mut().unwrap().remove("pngBase64").unwrap();
                let mut reply = json!({"isError":false,"content":[{"type":"text","text":result.to_string()},{"type":"image","mimeType":"image/png","data":data}]});
                if structured {
                    reply["structuredContent"] = result;
                }
                return Ok(reply);
            }
            Ok(mut result) if matches!(name, "preview" | "render") => {
                let png = result
                    .get_mut("pngBase64")
                    .map(Value::take)
                    .ok_or_else(|| RpcError(-32603, "Could not encode preview".into()))?;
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
                    .ok_or_else(|| RpcError(-32603, "Could not encode export".into()))?;
                let filename = metadata["filename"]
                    .as_str()
                    .ok_or_else(|| RpcError(-32603, "Missing export filename".into()))?;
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
                return Err(RpcError::invalid(format!("Unknown tool: {name}")));
            }
            Err(e) => (json!({"error":e,"revision":s.revision}), true),
        };
        let mut reply =
            json!({"isError":failed,"content":[{"type":"text","text":data.to_string()}]});
        if structured {
            reply["structuredContent"] = data;
        }
        Ok(reply)
    }
}
