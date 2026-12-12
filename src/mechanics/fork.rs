//! Look for symmetric, inclined guide tubes above an axle and a coaxial sliding pair.
use super::{builder::Builder, geometry::*, rolling::Wheel};
use serde_json::json;

pub struct Fork {
    shaft: Part,
    pivot: V,
    axis: V,
    triple: Option<usize>,
}
pub fn detect(f: Frame, parts: &[Part]) -> Option<Fork> {
    let shaft = *parts
        .iter()
        .filter(|p| {
            let [x, y, z] = p.center;
            x > 0.11
                && x < 0.58
                && (0.62..1.95).contains(&y)
                && p.len > 0.85
                && p.len < 2.6
                && p.thickness < 0.23
                && p.line[1] > 0.72
                && p.line[0].abs() < 0.10
                && p.line[2] > -0.10
                && (z - y * p.line[2] / p.line[1]).abs() < 0.35
                && p.companion(parts).is_some()
        })
        .max_by(|a, b| a.len.total_cmp(&b.len))?;
    let pin = parts
        .iter()
        .filter(|p| {
            let [_, y, z] = p.center;
            p.side() < 0.06
                && y > shaft.center[1]
                && y < shaft.center[1] + 0.95
                && p.len > 0.25
                && p.thickness < 0.32
                && p.len < 1.1
                && dot(p.line, shaft.line) > 0.98
                && (z - shaft.center[2] - (y - shaft.center[1]) * shaft.line[2] / shaft.line[1])
                    .abs()
                    < 0.35
        })
        .max_by(|a, b| (a.len / a.thickness.max(1e-5)).total_cmp(&(b.len / b.thickness.max(1e-5))));
    let [_, y, z] = shaft.center;
    let pivot = f.world(pin.map_or([0., y, z], |p| p.center));
    let axis = unit(sub(f.world(pin.unwrap_or(&shaft).line), f.origin))?;
    Some(Fork {
        shaft,
        pivot,
        axis,
        triple: pin.map(|p| p.i),
    })
}
impl Fork {
    pub fn bind(self, b: &mut Builder, f: Frame, w: &Wheel, parts: &[Part]) -> String {
        let shaft = self.shaft;
        let axis = unit(sub(f.world(shaft.line), f.origin)).unwrap();
        let mut upper = vec![];
        let mut lower = vec![];
        let mut sleeves = vec![];
        let mut guards = vec![];
        let mut cables = vec![];
        let [_, cy, cz] = shaft.center;
        let incline = shaft.line[2] / shaft.line[1];
        for p in parts {
            if b.used.contains(&p.i) || w.members.contains(&p.i) {
                continue;
            }
            let [_, y, z] = p.center;
            let off = z - cz - (y - cy) * incline;
            let guide = (p.side() - shaft.side()).abs() < 0.095 && off.abs() < 0.125;
            if p.in_hub() || (guide && y > 0. && y < cy * 0.55 && p.size[1] < 0.92) {
                lower.push(p.i);
            } else if guide
                && y > 0.44
                && y < cy
                && p.len > 0.36
                && p.len < shaft.len * 0.8
                && dot(p.line, shaft.line) > 0.98
                && p.thickness > shaft.thickness * 1.15
            {
                sleeves.push(p.i);
            } else if p.guard() {
                upper.push(p.i);
                guards.push(p.i);
            } else if p.size[1] > 1.05
                && y > 0.95
                && y < 1.8
                && p.size[0] < 0.76
                && p.size[2] < 1.13
                && p.side() > 0.08
                && off.abs() < 0.62
                && p.thickness > 0.16
                && p.len > 1.25
            {
                cables.push(p.i);
            } else if (guide && y > 0.55 && y < cy + 1.2)
                || (y > 0.72 && y < 1.28 && p.side() < 0.23 && z.abs() < 1.05 && p.extent() < 0.34)
                || (y > cy - 0.18
                    && y < cy + 1.43
                    && z < 1.40
                    && z > -0.14
                    && off < 0.32
                    && p.side() < 1.53
                    && p.size[2] < 1.05
                    && p.size[1] < 1.10)
            {
                upper.push(p.i);
            }
        }
        if !upper.contains(&shaft.i) {
            upper.push(shaft.i);
        }
        let pivot = self.pivot;
        b.parameters["steer"] = json!(17.);
        let strength = if self.triple.is_some() { 0.9 } else { 0.71 };
        b.features.push(json!({"kind":"steering","pivot":pivot,"axis":self.axis,"confidence":strength,
            "evidence":"Opposed long tubes, parallel above the same axle","centralPin":self.triple.map(|i|&b.meshes[i].name)}));
        b.joint(
            json!({"id":"steering","kind":"hinge","axis":self.axis,"pivot":pivot,
            "keys":[[0,0],[1.5,"$steer"],[3,0],[4.5,{"$neg":["$steer"]}],[6,0]],
            "ease":"smooth","limits":[-30,30]}),
            &upper,
            None,
            5.,
        );
        let sliding = lower.iter().any(|&i| {
            parts[i].len > 0.36
                && dot(parts[i].line, shaft.line) > 0.985
                && (parts[i].side() - shaft.side()).abs() < 0.09
        });
        if !sliding {
            b.warnings
                .push("No separate sliding tubes found. Fork travel omitted.".into());
            let mut fixed = lower;
            fixed.extend(sleeves);
            fixed.extend(cables);
            if !fixed.is_empty() {
                b.joint(
                    json!({"id":"forkMount","kind":"slider","axis":axis,"keys":[[0,0]]}),
                    &fixed,
                    Some("steering"),
                    0.,
                );
            }
            return "steering".into();
        }
        b.parameters["stroke"] = json!(0.17 * f.r);
        b.features.push(json!({"kind":"fork","axis":axis,"confidence":0.82,
            "evidence":"Lower guide aligned with a longer tube beside the axle","sleeves":sleeves.len()}));
        b.joint(
            json!({"id":"fork","kind":"slider","axis":axis,"ease":"smooth","limits":[0,0.30*f.r],
            "keys":[[0,0],[0.75,"$stroke"],[1.6,0],[3,0],[3.9,"$stroke"],[4.8,0],[6,0]]}),
            &lower,
            Some("steering"),
            0.04 * f.r,
        );
        b.attached(w.members[0], lower[0], w.center, 1e-5 * f.r);
        for (n, i) in sleeves.into_iter().chain(cables).take(14).enumerate() {
            let p = parts[i];
            let mid = f.world(p.center);
            let long = p.size[1] > 1.05;
            let dir = if long {
                unit(sub(f.world(p.line), f.origin)).unwrap()
            } else {
                axis
            };
            let half = scale(dir, 0.5 * p.len * f.r);
            let top = add(mid, half);
            let bottom = sub(mid, half);
            b.joint(json!({"id":format!("forkLink{}",n+1),"kind":"link","pivot":top,"end":bottom,"to":"fork"}),
                &[i],Some("steering"),0.);
            b.attached(i, lower[0], bottom, f.r * 1e-5);
        }
        super::guard_check(b, w, &guards);
        "fork".into()
    }
}
