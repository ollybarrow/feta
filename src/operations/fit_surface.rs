//! Compress measured samples into a verified, editable surface without changing the scene.
mod sections;
mod solid;
mod views;

use super::{surface_error::measure, tool, Fault, Session};
use crate::{
    glb,
    inspect::import,
    model::{
        self,
        math::{scale, V},
        valid_name, Part, Shape, SplineSurface, Unit,
    },
};
use serde::Deserialize;
use serde_json::{json, Value};

pub(super) fn descriptors() -> Vec<Value> {
    let xyz = json!({"type":"array","minItems":3,"maxItems":3,"items":{"type":"number"}});
    let knots = json!({"type":"array","minItems":2,"maxItems":64,"items":{"type":"number"},
        "description":"Strictly increasing parameter values. Uniform by default."});
    let limit = json!({"type":"integer","minimum":2,"maximum":64,"default":64});
    let mut d = tool(
        "fit_surface",
        "Fit a compact editable spline_surface through measured XYZ samples. Rows follow v and columns u. Reserves half the tolerance for tessellation. Verifies all samples then optional checkpoints against both native and decoded Packed triangles. On pass use put with the returned metre part and ifRevision. On failure inspect report and refine the input.",
        json!({
            "name":{"type":"string","minLength":1,"maxLength":128},
            "unit":crate::protocol::schema()["properties"]["unit"],
            "grid":{"type":"array","minItems":2,"maxItems":64,"description":"Rectangular grid of world coordinates.",
                "items":{"type":"array","minItems":2,"maxItems":64,"items":xyz}},
            "u":knots,"v":knots,"flip":{"type":"boolean","default":false},
            "tolerance":{"type":"number","exclusiveMinimum":0,"description":"Total permitted deviation in input units (default metres)."},
            "maxRows":limit,"maxColumns":limit,
            "checkpoints":{"type":"array","minItems":1,"maxItems":16380,"items":xyz,
                "description":"Independent XYZ measurements. At most 16384 points including the grid."}
        }),
        &["name","grid","tolerance"],
    );
    d["inputSchema"]["examples"] = json!([{
        "name":"arch","unit":"mm","tolerance":0.2,
        "grid":[[[0,0,0],[50,0,12],[100,0,0]],[[0,40,0],[50,40,12],[100,40,0]]],
        "checkpoints":[[25,20,9]]
    }]);
    let stereo = views::descriptor(&d);
    let drawings = sections::descriptor(&d);
    let solid = solid::descriptor(&drawings);
    vec![d, stereo, drawings, solid]
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Request {
    name: String,
    #[serde(default)]
    unit: Unit,
    max_rows: Option<usize>,
    max_columns: Option<usize>,
    checkpoints: Option<Vec<V>>,
    #[serde(flatten)]
    shape: SplineSurface,
}

pub(super) fn run(_: &Session, op: &str, mut args: Value) -> Result<Value, Fault> {
    if op == "fit_solid_sections" {
        return solid::run(args);
    }
    if op == "fit_surface_sections" {
        return sections::run(args);
    }
    if op == "fit_surface_views" {
        let triangulation = views::reconstruct(&mut args)?;
        let mut result = fit(args, false)?;
        result["report"]["triangulation"] = triangulation;
        return Ok(result);
    }
    fit(args, false)
}

fn fit(args: Value, sections: bool) -> Result<Value, Fault> {
    let req = Request::deserialize(args)?;
    if !valid_name(&req.name) {
        return Err("invalid part name".into());
    }
    let mut input = Shape::SplineSurface(req.shape);
    req.unit.normalize(&mut input, None)?;
    let Shape::SplineSurface(source) = input else {
        unreachable!()
    };
    let solve = if sections {
        SplineSurface::fit_sections
    } else {
        SplineSurface::fit
    };
    let fit = solve(
        &source,
        req.max_rows.unwrap_or(64),
        req.max_columns.unwrap_or(64),
    )?;
    let mut points: Vec<_> = source.grid.iter().flatten().copied().collect();
    let sample_count = points.len();
    if let Some(extra) = req.checkpoints {
        if extra.is_empty() || extra.len() + sample_count > 16_384 {
            return Err("supply at least one checkpoint and at most 16384 points in total".into());
        }
        points.extend(extra.into_iter().map(|q| scale(q, req.unit.metres())));
    }
    let mut report = json!({
        "sourceRows":source.grid.len(),
        "rows":fit.rows.len(),"columns":fit.columns.len(),"iterations":fit.iterations,
        "selectedRows":fit.rows,"worstGridIndex":fit.worst,
        "initialErrorMm":fit.initial*1000.,"fitErrorMm":fit.error*1000.,
        "toleranceMm":source.tolerance*1000.,"sampleCount":sample_count,
        "checkpointCount":points.len()-sample_count
    });
    if sections {
        report["selectedFractions"] = json!(fit.surface.u);
    } else {
        report["sourceColumns"] = json!(source.grid[0].len());
        report["selectedColumns"] = json!(fit.columns);
    }
    if !fit.accepted {
        report["reason"] = json!("control limit reached before meeting the fit tolerance");
        return Ok(json!({"pass":false,"part":null,"report":report}));
    }
    report["boundMm"] = json!(fit.surface.bound()? * 1000.);
    let part = Part {
        name: req.name,
        shape: Shape::SplineSurface(fit.surface),
        color: None,
        material: None,
    };
    let mesh = model::generate(&part)?;
    report["triangles"] = json!(mesh.indices.len() / 3);
    report["native"] = measure(&mesh, &points, source.tolerance)?;
    let decoded = import::glb(&glb::packed(&[&mesh])?)?;
    report["packed"] = measure(
        decoded.meshes.first().ok_or("missing packed surface")?,
        &points,
        source.tolerance,
    )?;
    let pass = report["native"]["pass"] == true && report["packed"]["pass"] == true;
    if !pass {
        report["reason"] =
            json!("surface misses reference samples; inspect worst and add measurements");
    }
    Ok(json!({"pass":pass,"part":pass.then_some(part),"report":report}))
}
