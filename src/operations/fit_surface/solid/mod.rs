//! Fit both boundaries of filled cuts. A single face and a normal offset
//! cannot in general recover a tapered wall.
#[cfg(test)]
mod flat;
mod input;
#[cfg(test)]
mod tests;
use super::{
    glb, import, measure, model, tool, valid_name, Fault, Part, Shape, SplineSurface, Unit, V,
};
use crate::{
    collision::check_panel,
    model::{
        math::{dot, sub},
        Mesh, Surface,
    },
    operations::modelling::thicken::screen,
};
use input::Request;
use serde_json::{json, Value};

pub(super) fn descriptor(surface: &Value) -> Value {
    let mut fields = surface["inputSchema"]["properties"].clone();
    let props = fields.as_object_mut().unwrap();
    props.remove("trace");
    props.remove("flip");
    fields["sections"]["description"]=json!("2..64 ordered parallel filled cuts. Match the right and down directions. Supply a clear border and one connected vertical ink run per occupied column. Up to 4194304 pixels per image, 16777216 total. Both edges count toward 16384 points including checkpoints.");
    fields["maxRows"]["description"] =
        json!("Each input section needs a row. Set at least the number of sections.");
    fields["maxColumns"]["description"] = json!(
        "Control columns per face before tessellation. Final contours can have at most 256 points."
    );
    fields["checkpoints"]["maxItems"] = json!(16376);
    fields["minWallMm"] = json!({"type":"number","exclusiveMinimum":0,
        "description":"Required sampled wall thickness in mm, independent of unit."});
    let mut d=tool("fit_solid_sections",
        "Fit an editable closed section_loft from both edges of calibrated filled sections, including variable thickness. Check both faces, caps, topology and sampled walls on native and Packed meshes. Returns a part on pass. Use in model_recipe or put.",
        fields,&["name","sections","tolerance","minWallMm"]);
    let image="iVBORw0KGgoAAAANSUhEUgAAAAsAAAAKCAAAAABHm/tfAAAAIUlEQVR4nGP8zwAHTAxIACH+H1kcF5sFSRsLkn5GHOYDAIx+Bg/DJTEcAAAAAElFTkSuQmCC";
    let drawing =
        |y: i32| json!({"imageBase64":image,"origin":[-1.5,y,8],"right":[1,0,0],"down":[0,0,-1]});
    d["inputSchema"]["examples"] = json!([{"name":"Taper","unit":"mm","minWallMm":0.8,
        "sections":[drawing(0),drawing(12)],"tolerance":0.2}]);
    d
}

fn verify(mesh: &Mesh, wall: f64, points: &[V], tolerance: f64) -> Result<Value, Fault> {
    let mut info = screen(mesh, wall)?;
    check_panel(mesh)?;
    let distances = measure(mesh, points, tolerance)?;
    info.as_object_mut()
        .unwrap()
        .extend(distances.as_object().unwrap().clone());
    Ok(info)
}

pub(super) fn run(args: Value) -> Result<Value, Fault> {
    let mut req: Request = serde_json::from_value(args)?;
    if !valid_name(&req.name) || req.min_wall_mm <= 0. {
        return Err("expected a valid part name and positive minWallMm".into());
    }
    let scans = req.read()?;
    let columns: Vec<_> = scans.top.grid.iter().map(Vec::len).collect();
    let fit = |edge: &SplineSurface| {
        edge.fit_traces(
            req.max_rows.unwrap_or(64),
            req.max_columns.unwrap_or(64),
            true,
        )
    };
    let upper = fit(&scans.top)?;
    let lower = fit(&scans.bottom)?;
    let tolerance = scans.top.tolerance;
    let mut report = json!({
        "sectionTrace":{"columnsPerSection":columns,"observations":scans.observations},
        "checkpointCount":scans.points.len()-scans.observations,
        "toleranceMm":tolerance*1000., "minWallMm":req.min_wall_mm,
        "upper":{"columns":upper.columns.len(),"fitErrorMm":upper.error*1000.},
        "lower":{"columns":lower.columns.len(),"fitErrorMm":lower.error*1000.}
    });
    if !upper.accepted || !lower.accepted {
        report["reason"] = json!("control limit reached before both edges met tolerance");
        return Ok(json!({"pass":false,"part":null,"report":report}));
    }
    let (solid, depth) = upper
        .surface
        .close_sections(&lower.surface, scans.down, scans.reverse)?;
    // Centre rays can miss a narrow rim. Also check every paired
    // measurement and every tessellated column, including both ends.
    let min_depth_mm = scans
        .top
        .grid
        .iter()
        .flatten()
        .zip(scans.bottom.grid.iter().flatten())
        .map(|(&a, &b)| dot(sub(b, a), scans.down))
        .fold(depth, f64::min)
        * 1000.;
    report["minSectionDepthMm"] = json!(min_depth_mm);
    if min_depth_mm < req.min_wall_mm * (1. - 1e-6) {
        report["reason"] = json!("paired section depth below minWallMm");
        return Ok(json!({"pass":false,"part":null,"report":report}));
    }
    report["rings"] = json!(solid.sections.len());
    report["pointsPerRing"] = json!(solid.sections[0].len());
    let mut part = Part {
        name: req.name,
        shape: Shape::SectionLoft(solid),
        color: None,
        material: Some(Surface {
            keep_positions: true,
            ..Default::default()
        }),
    };
    let mesh = model::generate(&part).or_else(|original| {
        // With a flat back opposite a curve, rounding may collapse a
        // cap triangle. Start ear clipping from the other face once.
        // A cyclic shift preserves every point, winding and side panel.
        if let Shape::SectionLoft(loft) = &mut part.shape {
            for ring in &mut loft.sections {
                let half = ring.len() / 2;
                ring.rotate_left(half);
            }
        }
        model::generate(&part).map_err(|_| original)
    })?;
    report["triangles"] = json!(mesh.indices.len() / 3);
    report["native"] = verify(&mesh, req.min_wall_mm, &scans.points, tolerance)?;
    let packed = import::glb(&glb::packed(&[&mesh])?)?;
    let delivered = packed.meshes.first().ok_or("missing delivered solid")?;
    report["packed"] = verify(delivered, req.min_wall_mm, &scans.points, tolerance)?;
    let pass = report["native"]["pass"] == true && report["packed"]["pass"] == true;
    if !pass {
        report["reason"] = json!("loft misses measured boundaries or checkpoints");
    }
    Ok(json!({"pass":pass,"report":report,"part":pass.then_some(part)}))
}
