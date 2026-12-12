//! A swingarm requires a pair of lateral rails terminating at a transverse pivot.
use super::{builder::Builder, geometry::*, rolling::Wheel};
use serde_json::json;

pub fn bind(b: &mut Builder, f: Frame, w: &Wheel, parts: &[Part]) -> Option<String> {
    let rail = parts
        .iter()
        .filter(|p| {
            let [x, y, z] = p.center;
            x > 0.13
                && x < 0.55
                && z > 0.38
                && z < 1.0
                && y.abs() < 0.46
                && p.line[2].abs() > 0.83
                && p.thickness < 0.28
                && p.size[2] > 0.77
                && p.size[2] < 2.0
                && (z - 0.5 * p.size[2]).abs() < 0.21
                && p.companion(parts).is_some()
        })
        .max_by(|a, b| a.len.total_cmp(&b.len))?;
    let other = rail.companion(parts)?;
    let [_, h, z] = rail.center;
    let pin = parts
        .iter()
        .filter(|p| {
            let [x, y, d] = p.center;
            x.abs() < 0.06
                && (d - 2. * z).abs() < 0.21
                && (y - 2. * h).abs() < 0.18
                && p.line[0].abs() > 0.99
                && p.size[0] > 1.4 * rail.side()
                && p.thickness < 0.21
        })
        .max_by(|a, b| a.size[0].total_cmp(&b.size[0]))?;
    let pivot = f.world(pin.center);
    let mut arm = vec![];
    let mut guards = vec![];
    let mut struts: [Vec<usize>; 2] = Default::default();
    let springs: Vec<_> = parts
        .iter()
        .filter(|p| {
            let [_, y, d] = p.center;
            y > 0.41
                && y < 0.94
                && d.abs() < 0.36
                && (p.side() - rail.side()).abs() < 0.15
                && p.line[1] > 0.83
                && p.len > 0.39
                && p.thickness < 0.26
                && p.thickness > 0.075
                && p.companion(parts).is_some()
        })
        .collect();
    for p in parts {
        if b.used.contains(&p.i) || w.members.contains(&p.i) {
            continue;
        }
        let [x, y, d] = p.center;
        let near = (p.side() - rail.side()).abs() < 0.155;
        if p.guard() {
            guards.push(p.i);
            continue;
        }
        if near
            && springs
                .iter()
                .any(|s| s.center[0] * x > 0. && (s.center[2] - d).abs() < 0.13)
            && p.size[2] < 0.27
            && y > 0.15
            && y < 1.04
            && p.size[0] < 0.25
        {
            struts[(x > 0.) as usize].push(p.i);
        } else if p.in_hub()
            || p.i == rail.i
            || p.i == other
            || (near
                && d > 0.01
                && d < pin.center[2] * 0.92
                && (y - h * d / z).abs() < 0.14
                && p.size[1] < 0.52
                && p.size[0] < 0.25
                && p.size[2] < 1.5)
        {
            arm.push(p.i);
        }
    }
    if !arm.contains(&rail.i) {
        return None;
    }
    let axis = if dot(cross(f.x, sub(w.center, pivot)), f.up) > 0. {
        f.x
    } else {
        scale(f.x, -1.)
    };
    b.parameters["swing"] = json!(4.);
    b.features.push(json!({"kind":"swingarm","axis":axis,"pivot":pivot,"pin":b.meshes[pin.i].name,
        "confidence":0.87,"evidence":"A symmetric pair of rails runs from the axle to a transverse pin"}));
    b.joint(
        json!({"id":"swingarm","kind":"hinge","axis":axis,"pivot":pivot,"ease":"smooth",
        "keys":[[0,0],[1,0],[1.85,"$swing"],[2.75,0],[4.2,0],[5,"$swing"],[6,0]],"limits":[0,9]}),
        &arm,
        None,
        1.,
    );
    b.attached(rail.i, pin.i, pivot, f.r * 1e-5);
    b.attached(rail.i, w.members[0], w.center, f.r * 1e-5);
    for (side, ids) in struts.iter().enumerate() {
        if ids.is_empty() {
            continue;
        }
        let Some(s) = springs.iter().find(|p| ids.contains(&p.i)) else {
            continue;
        };
        let near = |p: &&Part| {
            (p.center[0] - s.center[0]).abs() < 0.06
                && (p.center[2] - s.center[2]).abs() < 0.14
                && p.extent() < 0.15
        };
        let bottom = parts
            .iter()
            .filter(near)
            .filter(|p| (0.025..0.16).contains(&p.center[1]))
            .max_by(|a, b| {
                a.size[2]
                    .min(a.size[1])
                    .total_cmp(&b.size[2].min(b.size[1]))
            });
        let top = parts
            .iter()
            .filter(near)
            .filter(|p| (1.04..1.5).contains(&p.center[1]))
            .max_by(|a, b| {
                a.size[2]
                    .min(a.size[1])
                    .total_cmp(&b.size[2].min(b.size[1]))
            });
        if let (Some(top), Some(bottom)) = (top, bottom) {
            let anchor = f.world(top.center);
            let end = f.world(bottom.center);
            let name = format!("shock{}", side + 1);
            b.features.push(
                json!({"kind":"shock","id":name,"confidence":0.78,"pivot":anchor,"end":end,
                "evidence":"An elongated strut spans two compact mounts near the arm"}),
            );
            b.joint(
                json!({"id":name,"kind":"link","pivot":anchor,"end":end,"to":"swingarm"}),
                ids,
                None,
                0.005 * f.r,
            );
            b.attached(ids[0], rail.i, end, f.r * 1e-5);
            b.attached(ids[0], top.i, anchor, f.r * 1e-5);
        }
    }
    super::guard_check(b, w, &guards);
    Some("swingarm".into())
}
