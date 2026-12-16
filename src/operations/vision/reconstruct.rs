use super::{
    contours::{self, Point, Profile},
    mask::Source,
    Result,
};
use crate::session::Session;
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Default, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Interpretation {
    #[default]
    Solid,
    Outline,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Request {
    #[serde(flatten)]
    front: Source,
    top: Option<Source>,
    thickness_mm: Option<f64>,
    width_mm: f64,
    #[serde(default)]
    interpretation: Interpretation,
    simplify_px: Option<f64>,
}

struct Projection {
    sketch: Value,
    extent: f64,
    trace: Value,
}

fn contour(profile: &Profile, ring: &[Point], top: bool) -> Value {
    let [x0, y0, x1, y1] = profile.bounds;
    let height = if top { "$depth_mm" } else { "$height_mm" };
    let points = ring
        .iter()
        .map(|[x, y]| {
            let u = (x - x0) / (x1 - x0) - 0.5;
            let v = (0.5 - (y - y0) / (y1 - y0)) * if top { -1. } else { 1. };
            json!([{"$mul":[u,"$width_mm"]},{"$mul":[v,height]}])
        })
        .collect::<Vec<_>>();
    json!({"type":"polygon","points_mm":points})
}

fn projection(source: &Source, request: &Request, top: bool, tolerance: f64) -> Result<Projection> {
    let mask = source.decode()?;
    let profile = contours::trace(
        &mask,
        matches!(request.interpretation, Interpretation::Outline),
        tolerance,
    )?;
    let [x0, y0, x1, y1] = profile.bounds;
    let pitch = request.width_mm / (x1 - x0);
    let extent = (y1 - y0) * pitch;
    if pitch < 0.00001 || !(0.01..=1_000_000.).contains(&extent) {
        return Err("calibration outside supported CAD resolution or dimensions".into());
    }
    let id = if top { "top" } else { "front" };
    let plane = if top { "xz" } else { "xy" };
    let origin = if top {
        json!([0,{"$mul":[-0.5,"$height_mm"]},0])
    } else {
        json!([0,0,{"$mul":[-0.5,"$depth_mm"]}])
    };
    let sketch = json!({"id":id,"op":"sketch","plane":plane,"origin_mm":origin,
        "profile":contour(&profile,&profile.outer,top),
        "holes":profile.holes.iter().map(|ring|contour(&profile,ring,top)).collect::<Vec<_>>()});
    let trace = json!({"mode":mask.mode,"threshold":mask.threshold,"imageSizePx":[mask.width,mask.height],
        "boundsPx":profile.bounds,"mmPerPixel":pitch,"extentMm":[request.width_mm,extent],
        "areaMm2":profile.area*pitch*pitch,"outerVertices":profile.outer.len(),"cutouts":profile.holes.len(),
        "ignoredLoops":profile.ignored,"touchesBorder":mask.border,"edgeUncertaintyMm":(0.5+tolerance)*pitch});
    Ok(Projection {
        sketch,
        extent,
        trace,
    })
}

pub(super) fn build(s: &Session, args: Value) -> Result<Value> {
    let input: Request = serde_json::from_value(args)?;
    let tolerance = input.simplify_px.unwrap_or(0.65);
    if !(0.01..=1_000_000.).contains(&input.width_mm) || !(0.0..=4.).contains(&tolerance) {
        return Err("widthMm must be 0.01..1000000 and simplifyPx 0..4".into());
    }
    let front = projection(&input.front, &input, false, tolerance)?;
    let mut features = vec![
        front.sketch,
        json!({"id":"front_body","op":"extrude","sketch":"front","distance_mm":"$depth_mm"}),
    ];
    let mut traces = json!({"front":front.trace});
    let (depth, output, assumption) = if let Some(top) = &input.top {
        let top = projection(top, &input, true, tolerance)?;
        traces["top"] = top.trace;
        features.extend([
            top.sketch,
            json!({"id":"top_body","op":"extrude","sketch":"top","distance_mm":"$height_mm"}),
            json!({"id":"hull","op":"intersect","target":"front_body","tool":"top_body"}),
        ]);
        (top.extent,"hull","Visual hull of aligned front and top projections. Hidden recesses are unknown. Check the intersection with cad_build.")
    } else {
        let depth = input
            .thickness_mm
            .filter(|d| (0.01..=1_000_000.).contains(d))
            .ok_or("thicknessMm must be 0.01..1000000")?;
        (
            depth,
            "front_body",
            "Constant depth with through cutouts. Thickness is user supplied.",
        )
    };
    let design = json!({"version":1,"name":"Traced profile","units":"mm","features":features,"outputs":[output],
        "parameters":{"width_mm":input.width_mm,"height_mm":front.extent,"depth_mm":depth},
        "constraints":(["width_mm","height_mm","depth_mm"].map(|key|json!({"label":format!("Positive {key}"),"left":format!("${key}"),"op":">","right":0})))});
    crate::cad::tools::run(s, "cad_history", json!({"design":design}))?;
    Ok(
        json!({"design":design,"sizeMm":[input.width_mm,front.extent,depth],"projections":traces,
        "assumptions":[assumption,"Orthographic, square pixels, known overall width. Edge uncertainty includes half a pixel plus simplification only. Verify calibration, threshold, outlines and perspective against the real part."]}),
    )
}
