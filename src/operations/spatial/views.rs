use super::{arg, optional, Fault, Mesh};
use crate::{drawing, inspect::image::Image, operations::Preview, session::Session};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};

pub(super) fn section(meshes: &[&Mesh], args: &Value) -> Result<Value, Fault> {
    let view: String = arg(args, "view")?;
    let plane: f64 = arg(args, "sectionMm")?;
    let format: String = optional(args, "format", "svg".to_owned())?;
    let mime = match format.as_str() {
        "svg" => "image/svg+xml",
        "pdf" => "application/pdf",
        "dxf" => "image/vnd.dxf",
        _ => return Err("section format must be svg, pdf or dxf".into()),
    };
    let data = drawing::encode(meshes, &format, &view, Some(plane))?;
    if data.len() > 6 << 20 {
        return Err("section exceeds 6 MiB. Select fewer parts".into());
    }
    Ok(
        json!({"view":view,"sectionMm":plane,"filename":format!("section.{format}"),
        "mimeType":mime,"bytes":data.len(),"dataBase64":STANDARD.encode(data)}),
    )
}

// Transparent pixels can have arbitrary hidden RGB. Compare premultiplied
// colour channels and opacity so invisible differences do not count.
fn visible([r, g, b, a]: [u8; 4]) -> [u8; 4] {
    let premultiply = |v: u8| ((u16::from(v) * u16::from(a) + 127) / 255) as u8;
    [premultiply(r), premultiply(g), premultiply(b), a]
}

pub(super) fn compare(s: &Session, args: Value) -> Result<Value, Fault> {
    let threshold: u8 = optional(&args, "threshold", 0)?;
    let encoded = args["referenceBase64"]
        .as_str()
        .ok_or("supply referenceBase64 as a PNG")?;
    let data = STANDARD
        .decode(encoded)
        .map_err(|_| "invalid base64 in referenceBase64")?;
    if !data.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Err("referenceBase64 must encode a PNG".into());
    }
    let mut reference = Image::decode(&data)?;
    let dimensions = [reference.w, reference.h];
    let side = reference.w.min(reference.h);
    let size = side.clamp(64, 768);
    let margin = [(reference.w - side) / 2, (reference.h - side) / 2];
    let mut preview: Preview = serde_json::from_value(args)?;
    preview.size = Some(size);
    let (png, mut report) = preview.render(s)?;
    let frame = Image::decode(&png)?;
    let mut lower = [size; 2];
    let mut upper = [0; 2];
    let mut count = 0;
    let mut total = 0u64;
    let mut worst = 0;
    // Sample only the centred square, keeping the original aspect ratio.
    if reference.w != reference.h {
        for y in 0..side {
            let start = (margin[1] + y) * reference.w + margin[0];
            reference.pixels.copy_within(start..start + side, y * side);
        }
        reference.w = side;
        reference.h = side;
        reference.pixels.truncate(side * side);
    }
    for y in 0..size {
        for x in 0..size {
            let expected = visible(reference.resized_pixel(x, y, size, size));
            let actual = visible(frame.pixels[y * size + x]);
            let mut maximum = 0;
            for (a, b) in expected.into_iter().zip(actual) {
                let error = a.abs_diff(b);
                maximum = maximum.max(error);
                total += u64::from(error);
            }
            worst = worst.max(maximum);
            if maximum > threshold {
                count += 1;
                lower = [lower[0].min(x), lower[1].min(y)];
                upper = [upper[0].max(x), upper[1].max(y)];
            }
        }
    }
    report["comparison"] = json!({"referenceSize":dimensions,
        "cropOrigin":margin,"cropSide":side,"threshold":threshold,"maxError":worst,
        "meanAbsoluteError":total as f64/(4*size*size) as f64,
        "changedPixels":count,"changedFraction":count as f64/(size*size) as f64,
        "changedBoundsPx":(count>0).then_some([lower,upper])});
    Ok(report)
}
