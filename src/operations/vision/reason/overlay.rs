//! Paint each box over a dark keyline so it reads over both light and dark parts.
use super::super::Result;
use crate::inspect::image::Image;
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};

const KEYLINE: [u8; 4] = [18, 24, 36, 255];
const SELECTION: [u8; 4] = [44, 222, 255, 255];
const ISSUE: [u8; 4] = [255, 178, 38, 255];
const DIFFERENCE: [u8; 4] = [255, 74, 129, 255];

fn outline(img: &mut Image, [x, y, w, h]: [usize; 4], color: [u8; 4]) {
    let (right, bottom) = (x + w - 1, y + h - 1);
    for i in x..=right {
        img.pixels[y * img.w + i] = color;
        img.pixels[bottom * img.w + i] = color;
    }
    for j in y..=bottom {
        img.pixels[j * img.w + x] = color;
        img.pixels[j * img.w + right] = color;
    }
}

fn highlight(img: &mut Image, bounds: &Value, color: [u8; 4]) -> Result<()> {
    if bounds.is_null() {
        return Ok(());
    }
    let [x, y, w, h]: [usize; 4] = serde_json::from_value(bounds.clone())?;
    let (l, t) = (x.saturating_sub(1), y.saturating_sub(1));
    outline(
        img,
        [l, t, (x + w + 1).min(img.w) - l, (y + h + 1).min(img.h) - t],
        KEYLINE,
    );
    outline(img, [x, y, w, h], color);
    Ok(())
}

fn annotate(img: &mut Image, report: &Value) -> Result<()> {
    for issue in report["issues"].as_array().into_iter().flatten() {
        highlight(img, &issue["bounds"], ISSUE)?;
    }
    for pair in report["contrast"]["weakPairs"]
        .as_array()
        .into_iter()
        .flatten()
    {
        highlight(img, &pair["bounds"], ISSUE)?;
    }
    for region in report["comparison"]["regions"]
        .as_array()
        .into_iter()
        .flatten()
    {
        highlight(img, &region["bounds"], DIFFERENCE)?;
    }
    highlight(img, &report["region"]["bounds"], SELECTION)?;
    if let Some(point) = report.get("point") {
        let [x, y]: [usize; 2] = serde_json::from_value(point["pixel"].clone())?;
        // Leave the picked pixel intact at the centre of a small reticle.
        for offset in -6isize..=6 {
            if offset.abs() < 2 {
                continue;
            }
            let color = if offset.abs() == 6 {
                KEYLINE
            } else {
                SELECTION
            };
            if let Some(i) = x.checked_add_signed(offset).filter(|&i| i < img.w) {
                img.pixels[y * img.w + i] = color;
            }
            if let Some(j) = y.checked_add_signed(offset).filter(|&j| j < img.h) {
                img.pixels[j * img.w + x] = color;
            }
        }
    }
    Ok(())
}

pub(super) fn attach(
    report: &mut Value,
    pixels: Vec<[u8; 4]>,
    size: usize,
    labels: bool,
) -> Result<()> {
    let mut img = Image {
        w: size,
        h: size,
        pixels,
    };
    if labels {
        annotate(&mut img, report)?;
        report["legend"] = json!({"amber":"visibility, framing or contrast","pink":"reference difference","cyan":"selection"});
    }
    let mut bytes = Vec::new();
    img.encode_png(&mut bytes, true)?;
    report["pngBase64"] = Value::String(STANDARD.encode(bytes));
    Ok(())
}
