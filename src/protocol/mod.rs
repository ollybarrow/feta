mod json;
mod mcp;
mod tools;

use crate::{operations, session::Session};
use serde_json::{json, Value};
use std::io::{self, BufRead, Read, Write};

pub use json::parse as parse_unique;
pub use tools::schema;
pub(crate) use tools::{catalogue, descriptor, motion_groups_schema, motion_schema, tool};
pub const MAX_INPUT: usize = 8 << 20;

pub fn serve(mcp: bool) -> Result<(), String> {
    serve_io(mcp, io::stdin().lock(), io::stdout().lock())
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Mode {
    #[default]
    Full,
    Compact,
    Discover,
}

pub fn serve_discovery() -> Result<(), String> {
    serve_mode(
        true,
        Mode::Discover,
        io::stdin().lock(),
        io::stdout().lock(),
    )
}

pub fn serve_compact() -> Result<(), String> {
    serve_mode(true, Mode::Compact, io::stdin().lock(), io::stdout().lock())
}

fn serve_io(mcp: bool, input: impl BufRead, output: impl Write) -> Result<(), String> {
    serve_mode(mcp, Mode::Full, input, output)
}

fn serve_mode(
    mcp: bool,
    mode: Mode,
    mut input: impl BufRead,
    mut output: impl Write,
) -> Result<(), String> {
    let mut session = Session::default();
    let mut rpc = mcp::Connection::new(mode);
    let mut line = Vec::with_capacity(4096);
    loop {
        line.clear();
        let n = (&mut input)
            .take((MAX_INPUT + 2) as u64)
            .read_until(b'\n', &mut line)
            .map_err(|e| e.to_string())?;
        if n == 0 {
            return Ok(());
        }
        if line.last() == Some(&b'\n') {
            line.pop();
            if line.last() == Some(&b'\r') {
                line.pop();
            }
        }
        if line.len() > MAX_INPUT {
            return Err("request exceeds 8 MiB".into());
        }
        let request = json::parse(&line);
        let reply = if mcp {
            rpc.handle(&mut session, request)
        } else {
            Some(ndjson(&mut session, request))
        };
        if let Some(value) = reply {
            serde_json::to_writer(&mut output, &value).map_err(|e| e.to_string())?;
            output.write_all(b"\n").map_err(|e| e.to_string())?;
            output.flush().map_err(|e| e.to_string())?;
        }
    }
}

fn invalid(message: impl Into<String>) -> Value {
    json!({"ok":false,"error":{"code":"invalid_request","message":message.into()}})
}

fn ndjson(session: &mut Session, request: Result<Value, serde_json::Error>) -> Value {
    let mut request = match request {
        Ok(Value::Object(object)) => object,
        Ok(_) => return invalid("expected a request object"),
        Err(e) => return invalid(e.to_string()),
    };
    let id = request.remove("id");
    let args = request.remove("args").unwrap_or_else(|| json!({}));
    let op = request.remove("op").unwrap_or(Value::Null);
    let mut reply = if let Some(field) = request.keys().next() {
        invalid(format!("unknown field {field:?}"))
    } else if let Some(op) = op.as_str() {
        match operations::run(session, op, args) {
            Ok(result) => {
                let mut reply = json!({"ok":true});
                reply["result"] = result;
                reply
            }
            Err(err) => json!({"ok":false,"error":err}),
        }
    } else {
        invalid("op must be a string")
    };
    if let Some(id) = id {
        reply["id"] = id;
    }
    reply
}

#[cfg(test)]
mod tests;
