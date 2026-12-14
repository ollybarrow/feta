use super::tools;
use crate::{operations, session::Session};
use serde_json::{json, Value};

const VERSION: &str = "2025-11-25";

#[derive(Default)]
pub(super) struct Connection {
    negotiated: bool,
    initialized: bool,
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
    pub(super) fn handle(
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
            if method == "notifications/initialized" && self.negotiated && valid_params {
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
                Ok(json!({"tools":tools::descriptors()}))
            }
            "tools/call" => Self::call(s, p),
            _ => Err(RpcError(-32601, format!("Unknown method: {method}"))),
        }
    }

    fn initialize(&mut self, p: &Value) -> Result<Value, RpcError> {
        if self.negotiated {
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
        self.negotiated = true;
        Ok(json!({
            "protocolVersion":VERSION,"serverInfo":{"name":"feta","version":env!("CARGO_PKG_VERSION")},
            "capabilities":{"tools":{}},
            "instructions":"One modeling session per connection. Put a named part or load a scene, edit parts by name, then call export with a format to receive the file or batch for multiple files in a new directory. GLB defaults to Packed. Use history for shared branches and check out the desired revision before export."
        }))
    }

    fn call(s: &mut Session, mut params: Value) -> Result<Value, RpcError> {
        let args = params
            .as_object_mut()
            .and_then(|p| p.remove("arguments"))
            .unwrap_or_else(|| json!({}));
        let name = nonempty(&params["name"]);
        if !args.is_object() || name.is_none() {
            return Err(RpcError::invalid(
                "Expected a tool name and an arguments object",
            ));
        }
        let name = name.unwrap_or_default();
        let (data, failed) = match operations::run(s, name, args) {
            Ok(mut result) if name == "preview" => {
                let png = result
                    .get_mut("pngBase64")
                    .map(Value::take)
                    .ok_or_else(|| RpcError(-32603, "Could not encode preview".into()))?;
                return Ok(json!({"content":[{"type":"image","mimeType":"image/png","data":png}]}));
            }
            Ok(mut metadata)
                if matches!(name, "export" | "animate" | "understand")
                    && metadata.get("dataBase64").is_some() =>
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
                    "content":[{"type":"resource","resource":{"uri":uri,"mimeType":metadata["mimeType"]}}],
                    "structuredContent":metadata
                });
                reply["content"][0]["resource"]["blob"] = blob;
                return Ok(reply);
            }
            Ok(result) => (result, false),
            Err(e) if e.code == "unknown_operation" => {
                return Err(RpcError::invalid(format!("Unknown tool: {name}")));
            }
            Err(e) => (json!({"error":e,"revision":s.revision}), true),
        };
        let text = data.to_string();
        Ok(
            json!({"isError":failed,"structuredContent":data,"content":[{"type":"text","text":text}]}),
        )
    }
}
