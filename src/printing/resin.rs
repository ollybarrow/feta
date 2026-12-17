//! Read SL1 metadata and numbered exposure masks without extracting files.
#[cfg(test)]
mod tests;

use super::{Settings, LIMIT};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use std::{
    collections::HashSet,
    fmt::Write,
    io::{Cursor, Read},
};
use zip::unstable::read::ZipIterable;

const MAX_LAYERS: usize = 20_000;
const MASK_LIMIT: u64 = 16 << 20;

pub(super) fn inspect(
    data: &[u8],
    settings: &Settings,
    view: bool,
) -> Result<(Value, Option<String>), String> {
    if data.is_empty() || data.len() as u64 > LIMIT {
        return Err("expected a nonempty SL1 file up to 128 MiB".into());
    }
    // Parse entries incrementally so an untrusted directory cannot cause
    // allocation of a complete archive index before we check the file count.
    let mut archive = ZipIterable::try_new(Cursor::new(data), Default::default())
        .map_err(zip_error)?
        .enforce_header_consistency(true);
    if archive.len() > MAX_LAYERS + 32 {
        return Err("too many files in SL1 archive".into());
    }
    let mut entries = archive
        .files_with_cloned_reader(Default::default())
        .map_err(zip_error)?;
    let mut config = None;
    let mut resolution = None;
    let mut prefix = None;
    let mut numbers = HashSet::new();
    let (mut compressed, mut expanded) = (0u64, 0u64);
    let (head, tail) = include_str!("resin/index.html")
        .split_once("<!--MASKS-->")
        .unwrap();
    let mut html = view.then(|| head.to_owned());
    while let Some(entry) = entries.next() {
        let entry = entry.map_err(zip_error)?;
        let name = entry.name().map_err(zip_error)?.into_owned();
        if entry.enclosed_name().is_none()
            || entry.is_symlink()
            || name.len() > 512
            || name.contains('\\')
        {
            return Err("invalid SL1 entry path".into());
        }
        // Bound both advertised sizes and actual bytes read. Repeated offsets
        // in a malicious directory must not multiply decompression work.
        let size = entry.size();
        compressed = compressed.saturating_add(entry.compressed_size());
        expanded = expanded.saturating_add(size);
        if compressed > data.len() as u64 || expanded > LIMIT || size > MASK_LIMIT {
            return Err("SL1 archive exceeds 16 MiB per entry or 128 MiB expanded".into());
        }
        // PrusaSlicer places optional thumbnails in a subdirectory.
        if name.contains('/') || (name != "config.ini" && !name.ends_with(".png")) {
            continue;
        }
        if name == "config.ini" && (config.is_some() || size > 1 << 20) {
            return Err("duplicate or oversized SL1 config.ini".into());
        }
        let mut bytes = Vec::new();
        entry
            .take(size + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| format!("invalid SL1 data: {e}"))?;
        if bytes.len() as u64 != size {
            return Err("inconsistent SL1 entry size".into());
        }
        if name == "config.ini" {
            config = Some(String::from_utf8(bytes).map_err(|_| "invalid SL1 config.ini")?);
            continue;
        }
        let (base, index) = layer_name(&name)?;
        if prefix.get_or_insert_with(|| base.to_owned()) != base || !numbers.insert(index) {
            return Err("mixed or duplicate SL1 masks".into());
        }
        let dims = dimensions(&bytes)?;
        if resolution.get_or_insert(dims) != &dims {
            return Err("inconsistent SL1 mask dimensions".into());
        }
        if let Some(out) = &mut html {
            // The viewer receives only numeric measurements and base64 PNGs.
            write!(
                out,
                r#"<script type="application/octet-stream" id="mask-{index}">"#
            )
            .unwrap();
            STANDARD.encode_string(&bytes, out);
            out.push_str("</script>\n");
        }
    }
    let layers = numbers.len();
    let pixels = resolution.ok_or("no SL1 layer masks")?;
    if !(0..layers).all(|i| numbers.contains(&i)) {
        return Err("missing SL1 layer masks in sequence".into());
    }
    let config = config.ok_or("missing SL1 config.ini")?;
    let report = metadata(&config, layers, pixels, settings)?;
    if let Some(out) = &mut html {
        writeln!(
            out,
            r#"<script type="application/json" id="report">{report}</script>"#
        )
        .unwrap();
        out.push_str(tail);
    }
    Ok((report, html))
}

fn zip_error(e: zip::result::ZipError) -> String {
    format!("invalid SL1 archive: {e}")
}

fn layer_name(name: &str) -> Result<(&str, usize), String> {
    let stem = name.strip_suffix(".png").ok_or("expected SL1 mask")?;
    let (prefix, digits) = stem
        .split_at_checked(stem.len().saturating_sub(5))
        .ok_or("invalid SL1 mask name")?;
    if digits.len() != 5 || !digits.bytes().all(|c| c.is_ascii_digit()) {
        return Err("expected a five-digit SL1 mask index".into());
    }
    let index = digits
        .parse::<usize>()
        .map_err(|_| "invalid SL1 mask index")?;
    if index >= MAX_LAYERS {
        return Err("SL1 inspection supports up to 20000 layers".into());
    }
    Ok((prefix, index))
}

// Inspect PNG headers through the first IDAT. Never inflate the entire stack
// of pixels. Only the selected layer is decoded by the browser.
fn dimensions(bytes: &[u8]) -> Result<[u32; 2], String> {
    let mut png = png::Decoder::new(bytes);
    png.set_ignore_text_chunk(true);
    png.set_ignore_iccp_chunk(true);
    png.set_limits(png::Limits { bytes: 1 << 20 });
    let reader = png
        .read_info()
        .map_err(|e| format!("invalid SL1 PNG header: {e}"))?;
    let info = reader.info();
    if info.width > 16384
        || info.height > 16384
        || info.width * info.height > 64_000_000
        || info.color_type != png::ColorType::Grayscale
        || info.bit_depth != png::BitDepth::Eight
        || info.animation_control.is_some()
        || !bytes.ends_with(b"\0\0\0\0IEND\xaeB`\x82")
    {
        return Err("expected 8-bit grayscale SL1 masks up to 64 megapixels".into());
    }
    Ok([info.width, info.height])
}

fn metadata(
    config: &str,
    layers: usize,
    pixels: [u32; 2],
    settings: &Settings,
) -> Result<Value, String> {
    let number = |field: &str| -> Result<f64, String> {
        let mut matches = config
            .lines()
            .filter_map(|line| line.split_once('='))
            .filter(|(key, _)| key.trim() == field);
        let value = matches
            .next()
            .and_then(|(_, v)| v.trim().parse::<f64>().ok());
        value
            .filter(|v| v.is_finite() && *v >= 0. && matches.next().is_none())
            .ok_or_else(|| format!("missing or invalid SL1 {field}"))
    };
    let layer = number("layerHeight")?;
    let material = number("usedMaterial")?;
    let mass = material * settings.density;
    let cost = mass * settings.price_kg / 1000.;
    if layer == 0. || !mass.is_finite() || !cost.is_finite() {
        return Err("SL1 layer height or material estimate out of range".into());
    }
    Ok(json!({
        "format":"sl1", "layers":layers, "pixels":pixels, "layer_mm":layer,
        "material_ml":material, "mass_g":mass, "cost":cost,
        "time_s":number("printTime")?, "exposure_s":number("expTime")?,
        "initial_exposure_s":number("expTimeFirst")?
    }))
}
