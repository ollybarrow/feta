//! Optional image editing through Google's stateless Interactions API.
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use std::{
    env,
    io::Write,
    process::{Command, Stdio},
};

const INPUT_LIMIT: usize = 12 << 20;
const RESPONSE_LIMIT: usize = 16 << 20;
const RATIOS: &[&str] = &[
    "1:1", "1:4", "1:8", "2:3", "3:2", "3:4", "4:1", "4:3", "4:5", "5:4", "8:1", "9:16", "16:9",
    "21:9",
];
const PROMPT: &str = "Edit this exact 3D product frame into a realistic studio photograph. \
    Preserve camera, crop, geometry, silhouette, component positions, colors, lettering, \
    logos and background. Improve material texture, lighting and reflections only. \
    Do not add or remove objects, text, people or graphics.";

fn request(input: &[u8], aspect: &str) -> Result<Value, String> {
    if !RATIOS.contains(&aspect) {
        return Err("unsupported Nano Banana 3 aspect ratio".into());
    }
    if input.len() > INPUT_LIMIT || !input.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Err("Nano Banana 3 expects a PNG of at most 12 MiB".into());
    }
    Ok(json!({
        "model": "gemini-nano-banana-3",
        "store": false,
        "input": [
            {"type": "image", "mime_type": "image/png", "data": STANDARD.encode(input)},
            {"type": "text", "text": PROMPT}
        ],
        "response_format": {
            "type": "image", "mime_type": "image/png", "background":"opaque",
            "aspect_ratio": aspect, "image_size": "1K"
        }
    }))
}

fn image(bytes: &[u8]) -> Result<Vec<u8>, String> {
    if bytes.len() > RESPONSE_LIMIT {
        return Err("Gemini response exceeds 16 MiB".into());
    }
    let reply: Value = serde_json::from_slice(bytes).map_err(|_| "invalid Gemini response")?;
    if !reply["error"].is_null() || reply.get("status").is_some_and(|s| s != "completed") {
        return Err("Gemini image generation did not complete".into());
    }
    // Inputs and intermediate reasoning can also contain images. Only accept a final output.
    let data = reply["steps"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|step| step["type"] == "model_output")
        .filter_map(|step| step["content"].as_array())
        .flatten()
        .rfind(|part| part["type"] == "image" && part["mime_type"] == "image/png")
        .and_then(|part| part["data"].as_str())
        .ok_or("Gemini returned no PNG image")?;
    let png = STANDARD
        .decode(data)
        .map_err(|_| "invalid Gemini image encoding")?;
    let mut reader = png::Decoder::new(png.as_slice())
        .read_info()
        .map_err(|_| "invalid Gemini PNG")?;
    let (width, height) = reader.info().size();
    if width.max(height) > 4096 || width * height > 4_194_304 {
        return Err("Gemini image exceeds the 1K reference budget".into());
    }
    reader
        .next_frame(&mut vec![0; reader.output_buffer_size()])
        .map_err(|_| "invalid Gemini PNG")?;
    Ok(png)
}

pub(super) fn generate(input: &[u8], aspect: &str) -> Result<Vec<u8>, String> {
    let key = env::var("GEMINI_API_KEY").unwrap_or_default();
    if key.is_empty() || key.len() > 1024 || !key.bytes().all(|b| b.is_ascii_graphic()) {
        return Err("set GEMINI_API_KEY to use --enhance nano-banana-3".into());
    }
    let body = request(input, aspect)?;
    let python = if cfg!(windows) { "python" } else { "python3" };
    let mut child = Command::new(python)
        .args(["-I", "-S", "-B", "-c", include_str!("gemini/post.py")])
        .arg(RESPONSE_LIMIT.to_string())
        .env_remove("SSLKEYLOGFILE")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "Nano Banana 3 requires Python 3 on PATH")?;
    let sent = child
        .stdin
        .take()
        .unwrap()
        .write_all(body.to_string().as_bytes());
    let output = child
        .wait_with_output()
        .map_err(|_| "Gemini request failed")?;
    // Do not print remote error messages, response bodies or transport diagnostics.
    match output.status.code() {
        Some(0) if sent.is_ok() => image(&output.stdout),
        Some(10) => {
            Err("Gemini authentication failed. Check GEMINI_API_KEY and model access.".into())
        }
        Some(11) => Err("Gemini quota or rate limit reached".into()),
        Some(12) => Err("Gemini response exceeds 16 MiB".into()),
        Some(13) => Err("Gemini rejected the request. Check Nano Banana 3 availability.".into()),
        Some(14) => Err("Gemini redirect refused".into()),
        _ => Err("Gemini request failed. Check the network and service status.".into()),
    }
}

#[cfg(test)]
mod tests;
