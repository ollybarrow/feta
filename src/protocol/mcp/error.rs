use super::{json, Value};

pub(super) struct RpcError {
    code: i32,
    message: String,
    data: Option<Value>,
}

impl RpcError {
    pub(super) fn new(code: i32, message: String) -> Self {
        Self {
            code,
            message,
            data: None,
        }
    }

    pub(super) fn invalid(message: impl Into<String>) -> Self {
        Self::new(-32602, message.into())
    }

    // Keep the JSON-RPC invalid-params code for an unknown MCP operation.
    pub(super) fn unknown(name: &str, report: Option<Value>) -> Self {
        Self {
            data: report,
            ..Self::invalid(format!("Unknown tool: {name}"))
        }
    }

    pub(super) fn reply(&self, id: &Value) -> Value {
        let mut reply = json!({"jsonrpc":"2.0","id":id,
            "error":{"code":self.code,"message":self.message}});
        if let Some(data) = &self.data {
            reply["error"]["data"] = data.clone();
        }
        reply
    }
}
