//! Read the JSON and borrow the original stream when only GLB metadata changes.
use crate::inspect::access::idx;
use serde_json::Value;

pub(crate) fn length(bytes: &[u8]) -> Result<usize, String> {
    let value = bytes.first_chunk().ok_or("truncated GLB")?;
    Ok(u32::from_le_bytes(*value) as usize)
}

pub(crate) fn metadata(bytes: &[u8]) -> Result<(Value, &[u8]), String> {
    if bytes.get(..4) != Some(b"glTF")
        || length(&bytes[4..])? != 2
        || length(&bytes[8..])? != bytes.len()
        || bytes.get(16..20) != Some(b"JSON")
    {
        return Err("expected a GLB 2.0 with JSON chunk".into());
    }
    let (json, rest) = bytes[20..]
        .split_at_checked(length(&bytes[12..])?)
        .ok_or("invalid GLB JSON length")?;
    let doc = serde_json::from_slice(json).map_err(|e| e.to_string())?;
    Ok((doc, rest))
}

// Retain BIN padding because animated accessors must begin at word-aligned offsets.
pub(crate) fn payload<'a>(bytes: &'a [u8], doc: &Value) -> Result<&'a [u8], String> {
    let n = length(bytes.get(12..).ok_or("truncated GLB")?)?;
    let rest = bytes
        .get(20..)
        .and_then(|b| b.get(n..))
        .ok_or("invalid GLB JSON length")?;
    if !n.is_multiple_of(4)
        || rest.get(4..8) != Some(b"BIN\0")
        || doc["buffers"][0].get("uri").is_some()
    {
        return Err("expected an embedded GLB BIN chunk".into());
    }
    let size = length(rest)?;
    let len = idx(&doc["buffers"][0]["byteLength"])?;
    if size != rest.len() - 8 || !size.is_multiple_of(4) || len == 0 || len > size || size - len > 3
    {
        return Err("invalid GLB BIN length or padding".into());
    }
    Ok(&rest[8..])
}
