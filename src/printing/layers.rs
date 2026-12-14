//! Embed the indexed meshes once. The browser intersects them with each
//! requested plane, so file size is independent of print height or layer count.
use super::Settings;
use crate::model::Mesh;
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};

fn srgb(linear: f32) -> u8 {
    let v = if linear <= 0.0031308 {
        12.92 * linear
    } else {
        1.055 * linear.powf(1. / 2.4) - 0.055
    };
    (v * 255.).round() as u8
}

pub(super) fn preview(meshes: &[&Mesh], options: &Settings) -> Result<(String, Value), String> {
    if meshes.is_empty()
        || !options.layer_mm.is_finite()
        || options.layer_mm <= 0.
        || !options.bed_mm.iter().all(|v| v.is_finite() && *v > 0.)
    {
        return Err("layer preview needs geometry and positive layer and bed dimensions".into());
    }
    let mut parts = Vec::new();
    let mut data = Vec::new();
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    let (mut vertices, mut triangles) = (0, 0);
    for mesh in meshes {
        vertices += mesh.positions.len();
        triangles += mesh.indices.len() / 3;
        if vertices > 1_000_000 || triangles > 2_000_000 {
            return Err(
                "layer preview exceeds one million vertices or two million triangles".into(),
            );
        }
        if mesh.indices.is_empty() || !mesh.indices.len().is_multiple_of(3) {
            return Err("expected indexed triangles for layer preview".into());
        }

        // Little-endian f32 XYZ in bed millimetres, then local u32 indices.
        let mut used = vec![false; mesh.positions.len()];
        for &i in &mesh.indices {
            *used
                .get_mut(i as usize)
                .ok_or("invalid layer preview index")? = true;
        }
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        for (&[x, y, z], used) in mesh.positions.iter().zip(used) {
            for (axis, v) in [x, -z, y].map(|m| m * 1000.).into_iter().enumerate() {
                if !v.is_finite() {
                    return Err("nonfinite layer preview coordinate".into());
                }
                data.extend(v.to_le_bytes());
                if used {
                    let mm = f64::from(v);
                    min[axis] = min[axis].min(mm);
                    max[axis] = max[axis].max(mm);
                    if axis == 2 {
                        lo = lo.min(mm);
                        hi = hi.max(mm);
                    }
                }
            }
        }
        for &i in &mesh.indices {
            data.extend(i.to_le_bytes());
        }
        let [r, g, b, _] = mesh.color.map(srgb);
        parts.push(
            json!({"name":mesh.name, "color":format!("#{r:02x}{g:02x}{b:02x}"),
            "vertices":mesh.positions.len(),"indices":mesh.indices.len(),"lo":lo,"hi":hi}),
        );
    }

    // Absorb sub-ULP overshoot when a nominal layer boundary is stored as f32.
    let ratio = max[2] / options.layer_mm;
    if !(0. ..=u32::MAX as f64).contains(&ratio) {
        return Err("layer preview needs a nonnegative, representable build height".into());
    }
    let layers = (ratio - ratio * f64::from(f32::EPSILON)).ceil().max(1.) as u32;
    let size: [f64; 3] = std::array::from_fn(|i| max[i] - min[i]);
    let mut summary = json!({"layers":layers,"layer_mm":options.layer_mm,"sample":"midpoint",
        "bounds_mm":{"min":min,"max":max},"size_mm":size,"parts":parts.len(),
        "triangles":triangles,"toolpaths":false});
    let config = json!({"summary":summary, "parts":parts, "bed":options.bed_mm,
        "process":options.process,"material":options.material,"supports":options.supports,
        "nozzle":options.nozzle_mm,"infill":options.infill_percent,"overhang":options.overhang_deg,
        "exposure":options.exposure_s,"initialExposure":options.initial_exposure_s});
    // This JSON is inside an HTML raw-text element. A literal '</script>'
    // must never be allowed to end it, including in a user-supplied part name.
    let config = config.to_string().replace('<', "\\u003c");
    let (head, tail) = include_str!("layers/index.html")
        .split_once("<!--MODEL-->")
        .unwrap();
    let mut html = String::with_capacity(
        head.len() + tail.len() + config.len() + data.len().div_ceil(3) * 4 + 160,
    );
    html.push_str(head);
    html.push_str("<script id=\"config\" type=\"application/json\">");
    html.push_str(&config);
    html.push_str("</script>\n<script id=\"mesh\" type=\"application/octet-stream\">");
    STANDARD.encode_string(&data, &mut html);
    html.push_str("</script>");
    html.push_str(tail);
    summary["bytes"] = json!(html.len());
    Ok((html, summary))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wedge() -> Mesh {
        Mesh {
            name: "</script><img src=x onerror=alert(1)>".into(),
            color: [1., 0., 0., 1.],
            positions: vec![
                [0.125, 0., -0.25],
                [0.25, 0., -0.25],
                [0.125, 0.001, -0.125],
                [1., 1., 1.],
            ],
            indices: vec![0, 1, 2],
            ..Default::default()
        }
    }

    #[test]
    fn embeds_one_mesh_in_bed_coordinates_and_escapes_names() {
        let opts = Settings {
            layer_mm: 0.2,
            ..Settings::default()
        };
        let (html, summary) = preview(&[&wedge()], &opts).unwrap();
        assert_eq!(summary["bounds_mm"]["min"], json!([125., 125., 0.]));
        assert_eq!(summary["size_mm"], json!([125., 125., 1.]));
        assert_eq!(summary["layers"], 5);
        assert_eq!(summary["bytes"], html.len());
        assert_eq!(summary["toolpaths"], false);
        assert!(html.contains("#ff0000"));
        assert!(!html.contains("</script><img"));
        let payload = html
            .split("application/octet-stream\">")
            .nth(1)
            .unwrap()
            .split('<')
            .next()
            .unwrap();
        let bytes = STANDARD.decode(payload).unwrap();
        let point: Vec<_> = bytes[..12]
            .as_chunks::<4>()
            .0
            .iter()
            .copied()
            .map(f32::from_le_bytes)
            .collect();
        assert_eq!(point, [125., 250., 0.]);
        assert_eq!(bytes.len(), 4 * 12 + 3 * 4);
    }

    #[test]
    fn flat_geometry_can_still_be_inspected_in_a_preparation_report() {
        let mut flat = wedge();
        flat.positions[2][1] = 0.;
        let (_, summary) = preview(&[&flat], &Settings::default()).unwrap();
        assert_eq!(summary["layers"], 1);
        assert_eq!(summary["size_mm"][2], 0.);
    }

    #[test]
    fn layer_count_includes_partial_top_layer_without_repeating_geometry() {
        let opts = Settings {
            layer_mm: 0.3,
            ..Settings::default()
        };
        let (a, summary) = preview(&[&wedge()], &opts).unwrap();
        assert_eq!(summary["layers"], 4);
        let fine = Settings {
            layer_mm: 0.001,
            ..opts
        };
        let (b, summary) = preview(&[&wedge()], &fine).unwrap();
        assert_eq!(summary["layers"], 1000);
        assert!(a.len().abs_diff(b.len()) < 50);
        assert!(preview(&[], &fine).is_err());
        let mut invalid = wedge();
        invalid.indices[0] = 99;
        assert!(preview(&[&invalid], &fine).is_err());
    }
}
