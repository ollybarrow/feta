//! Divide oversized stock into keyed, full-scale, flat-printable sections.
mod layout;
mod profile;
mod schema;
mod verify;

use super::{super::optional, arg, candidate, normal, plate, Edit, Point, Result, Session};
use crate::model::Shape;
pub(in crate::operations::modelling) use schema::descriptor;
use serde_json::{json, Value};

struct Joint {
    depth: f64,
    web: f64,
    offset: f64,
    usable: [f64; 3],
}

impl Joint {
    fn from_args(args: &Value) -> Result<Self> {
        let bed: [f64; 3] = arg(args, "bedMm")?;
        let margin = optional(args, "marginMm", 5.)?;
        let depth = optional(args, "keyDepthMm", 8.)?;
        let web = optional(args, "minWebMm", 3.)?;
        let gap: f64 = arg(args, "clearanceMm")?;
        if !bed.iter().all(|v| (1.0..=5000.).contains(v))
            || !(0.0..=1000.).contains(&margin)
            || margin * 2. >= bed[0].min(bed[1])
            || !(2.0..=100.).contains(&depth)
            || !(0.1..=100.).contains(&web)
            || !(0.05..=2.).contains(&gap)
        {
            return Err("invalid bed, margin or dovetail dimensions in mm".into());
        }
        let mut usable = bed.map(|x| x / 1000.);
        for x in &mut usable[..2] {
            *x -= 2. * margin / 1000.;
        }
        let joint = Self {
            depth: depth / 1000.,
            // Leave headroom for rounding in the assembled export.
            web: (web + 0.015) / 1000.,
            offset: (gap + 0.015) / 1000.,
            usable,
        };
        if joint.engagement() <= 0.00005 {
            return Err("increase key depth or reduce clearance to retain a dovetail".into());
        }
        Ok(joint)
    }

    fn capacity(&self, width: f64) -> Option<f64> {
        let [x, y, _] = self.usable;
        if width <= x.min(y) {
            Some(x.max(y))
        } else if width <= x.max(y) {
            Some(x.min(y))
        } else {
            None
        }
    }
}

pub(in super::super) fn solve(mut edit: Edit<'_>, args: &Value) -> Result<(Value, Session)> {
    if args.get("parts").is_none() || edit.selected.len() != 1 {
        return Err("select one rectangular panel to split".into());
    }
    let target = edit.selected[0];
    let joint = Joint::from_args(args)?;
    let mut source = edit.scene.parts[target].clone();
    let k = normal(&source.shape)?;
    let stock = plate(&mut source.shape, k)?;
    let [u, v, _] = stock.plane.axes();
    let size = [u, v].map(|i| edit.group.high[i] - edit.group.low[i]);
    if stock.distance.abs() > joint.usable[2] {
        return Err("stock thicker than bed height".into());
    }
    if joint.capacity(size[1]).is_some_and(|cap| size[0] <= cap) {
        return Err("panel already fits flat on this bed".into());
    }
    let (layout, sections) = joint.sections(stock)?;
    let axis = ["x", "y", "z"][[u, v][layout.along]];
    let mut names = Vec::new();
    for (i, panel) in sections.into_iter().enumerate() {
        let mut part = source.clone();
        part.shape = Shape::ProfileExtrusion(panel);
        if i == 0 {
            names.push(part.name.clone());
            edit.scene.parts[target] = part;
        } else {
            part.name = format!("{} {}", source.name, i + 1);
            if edit.scene.parts.iter().any(|p| p.name == part.name) {
                return Err(format!("section name already used: {:?}", part.name).into());
            }
            names.push(part.name.clone());
            edit.scene.parts.push(part);
        }
    }
    let (scene, checked) = candidate(edit.scene)?;
    let mm = arg(args, "clearanceMm")?;
    let seams = verify::check(
        &checked,
        &names,
        &layout.cuts,
        mm,
        &joint,
        [u, v, k],
        edit.group,
    )?;
    let report = json!({"sections":names,"axis":axis,
        "keyDepthMm":joint.depth*1000.,"keyOffsetMm":layout.key*1000.,"engagementMm":joint.engagement()*1000.,
        "seams":seams,"bedMm":args["bedMm"],"marginMm":optional(args,"marginMm",5.)?});
    Ok((
        json!({"scene":scene,"bakedParts":[],"split":report}),
        checked,
    ))
}
