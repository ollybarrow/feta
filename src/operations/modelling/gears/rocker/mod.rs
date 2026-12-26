//! One eccentric gear does the work of both follower and crank.
mod envelope;
mod schema;
use super::{
    super::{linkage, pins::pin},
    arg, candidate, check, json, optional, valid_name, Edit, Pair, Part, Result, Session, Value,
};
use crate::model::{Contour, Shape};
pub(in super::super) use schema::descriptor;
use std::f64::consts::PI;

// Tooth phase follows the input axle. The eccentric instead follows the
// linkage baseline at zero crank angle. Both rotate about the same origin.
fn drill(pair: &Pair, layout: &linkage::layout::Layout) -> Result<(Shape, f64)> {
    let mut wheel = pair.shape(1)?;
    let Shape::ProfileExtrusion(ref mut body) = wheel else {
        return Err("expected an extruded gear".into());
    };
    let [u, v, _] = pair.plane.axes();
    let [x, y] = layout.stud_center;
    let center = [x - body.origin[u], y - body.origin[v]];
    let throw = center[0].hypot(center[1]);
    let n = pair.teeth[1] as f64;
    // Use the inscribed radius of the root chords, not the pitch circle.
    let root = (n / 2. - 1.25) * pair.module * (PI / n).cos();
    let web = (throw - pair.bore[1]).min(root - throw) - layout.stud_bore;
    if web < 0.001 {
        return Err("eccentric bore needs 1 mm of web to the shaft bore and tooth roots".into());
    }
    body.holes.push(Contour::Circle {
        center,
        radius: layout.stud_bore,
    });
    Ok((wheel, web))
}

pub(in super::super) fn solve(mut edit: Edit<'_>, args: &Value) -> Result<(Value, Session)> {
    let pins: [usize; 3] = edit
        .selected
        .as_slice()
        .try_into()
        .map_err(|_| "select driver, crank and rocker pins in order")?;
    let names: [String; 6] = arg(args, "names")?;
    let replace = optional(args, "replace", false)?;
    let [a, b, c] = pins.map(|i| &edit.scene.parts[i]);
    if args.get("parts").is_none()
        || names.iter().enumerate().any(|(i, n)| {
            !valid_name(n) || names[..i].contains(n) || [a, b, c].iter().any(|part| part.name == *n)
        })
    {
        return Err(
            "select three pins and six distinct output names different from the pins".into(),
        );
    }
    let mut pair = Pair::new([a, b], args, "thicknessMm")?;
    if pair.teeth[1] % pair.teeth[0] != 0 {
        return Err("one crank cycle requires a whole number of input turns".into());
    }
    let links = std::array::from_fn(|i| names[i + 1].clone());
    let layout = linkage::layout::design([b, c], &links, args, Some(pin(a)?.span))?;
    for center in &mut pair.center {
        center[pair.plane.axes()[2]] = layout.layer;
    }
    let (follower, web) = drill(&pair, &layout)?;
    envelope::check(&edit, &names, &pair, &layout, args)?;
    let [_, arm, rod, first, last] = layout.shapes;
    let shapes = [pair.shape(0)?, follower, arm, rod, first, last];
    let colors = [
        "#D88841", "#168B89", "#C85B3F", "#5577AA", "#E2BD77", "#E2BD77",
    ];
    let mut ids = [0; 6];
    let parts = &mut edit.scene.parts;
    for (i, (name, shape)) in names.into_iter().zip(shapes).enumerate() {
        ids[i] = match (replace, parts.iter().position(|p| p.name == name)) {
            (true, Some(index)) => {
                parts[index].shape = shape;
                index
            }
            (false, None) => {
                parts.push(Part {
                    name,
                    shape,
                    color: Some(colors[i].into()),
                    material: None,
                });
                parts.len() - 1
            }
            (true, None) => return Err(format!("missing drive part to replace {name:?}").into()),
            (false, Some(_)) => return Err(format!("part {name:?} already exists").into()),
        };
    }
    let (scene, checked) = candidate(edit.scene)?;
    let meshes = checked.meshes();
    let [a, b, c] = pins.map(|i| meshes[i]);
    let [drive, wheel, arm, rod, x, y] = ids.map(|i| meshes[i]);
    let mut gears = check::measure(&pair, [drive, wheel], [a, b])?;
    let mut report = layout.report;
    report["bores"] = linkage::measure([b, c, wheel, arm, rod, x, y], layout.clearance)?;
    // Preserve the closed-loop solution and its reversal keys. Derive
    // driver rotation from crank rotation, eliminating a second timeline.
    let turns = pair.teeth[1] / pair.teeth[0];
    let motion = &mut report["motion"];
    motion["name"] = json!("Geared rocker cycle");
    let axis = motion["joints"][0]["axis"].clone();
    motion["joints"].as_array_mut().unwrap().push(json!({
        "id":"driver","kind":"hinge","parts":[format!("part:{}",drive.name)],
        "axis":axis,"pivot":pair.center[0],"drive":{"joint":"crank","ratio":-(turns as f64)}
    }));
    gears.as_object_mut().unwrap().remove("motion");
    report["gears"] = gears;
    report["inputTurns"] = json!(turns);
    report["eccentricWebMm"] = json!(web * 1000.);
    Ok((
        json!({"scene":scene, "bakedParts":[], "gearedRocker":report}),
        checked,
    ))
}
