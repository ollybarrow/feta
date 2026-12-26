//! Check the indexed solids at both precisions. A clear aperture through
//! each plate alone says nothing about obstructions between or behind them.
use super::{projection, Pattern, Result, Value, V};
use crate::{glb, inspect::import, model::Mesh};
use serde_json::json;

const TOL: f64 = 0.000005;

struct Joint<'a> {
    pattern: &'a Pattern,
    seat: V,
    panels: [&'a str; 2],
    bolt: &'a str,
    nut: &'a str,
}

fn vertices(mesh: &Mesh) -> impl Iterator<Item = V> + '_ {
    mesh.indices
        .iter()
        .map(|&i| mesh.positions[i as usize].map(f64::from))
}

impl Joint<'_> {
    fn measure(&self, meshes: &[&Mesh]) -> Result<Value> {
        let p = self.pattern;
        let axes = p.plane.axes();
        let [u, v, k] = axes;
        let s = self.seat;
        let pos = |q: V| (q[k] - s[k]) * p.axis[k];
        let radius = |q: V| (q[u] - s[u]).hypot(q[v] - s[v]);
        let span = |mesh: &Mesh| {
            vertices(mesh)
                .map(pos)
                .fold([f64::INFINITY, f64::NEG_INFINITY], |[lo, hi], z| {
                    [lo.min(z), hi.max(z)]
                })
        };
        let find = |n: &str| {
            meshes
                .iter()
                .copied()
                .find(|m| m.name == n)
                .ok_or("missing fastener assembly part")
        };
        let bolt = find(self.bolt)?;
        let nut = find(self.nut)?;
        let [top, tip] = span(bolt);
        let [base, end] = span(nut);
        // The bolt's only non-axis rings are the two head and two shaft
        // rims. Bound the entire polygonal shaft by its furthest vertex.
        let split = (p.head + p.shaft) * 0.5;
        let mut seat = f64::NEG_INFINITY;
        let mut shaft = 0_f64;
        let mut head = 0_f64;
        for q in vertices(bolt) {
            let r = radius(q);
            if r <= split {
                shaft = shaft.max(r);
            } else {
                head = head.max(r);
                seat = seat.max(pos(q));
            }
        }
        let corner = vertices(nut).map(radius).fold(0., f64::max);
        let panels = [find(self.panels[0])?, find(self.panels[1])?];
        let [a, b] = p.recess.as_ref().map_or([0.; 2], |r| r.depth);
        let front = span(panels[0])[0] + a;
        let rear = span(panels[1])[1] - b;
        let error = [
            top + p.height,
            tip - p.length,
            head - p.head,
            shaft - p.shaft,
            corner - p.corner,
            seat,
            seat - front,
            base - rear,
            base - p.grip,
            end - p.grip - p.thickness,
            tip - end - (p.length - p.grip - p.thickness),
        ]
        .into_iter()
        .map(f64::abs)
        .fold(0., f64::max);
        if error > TOL || projection::open_radius(nut, s, axes) <= shaft || shaft <= 0. {
            return Err(format!("invalid bolt or nut fit for {:?}", self.bolt).into());
        }

        let slab = |mesh: &Mesh, a: f64, b: f64| {
            let (x, y) = (s[k] + a * p.axis[k], s[k] + b * p.axis[k]);
            projection::slab_radius(mesh, s, axes, [x.min(y), x.max(y)])
        };
        let mut gap = f64::INFINITY;
        let mut nearest = "";
        for &mesh in meshes {
            let name = mesh.name.as_str();
            if name == self.bolt || name == self.nut {
                continue;
            }
            let space = slab(mesh, seat, tip) - shaft;
            if space < gap {
                gap = space;
                nearest = name;
            }
            if !self.panels.contains(&name)
                && (slab(mesh, top, seat) <= head || slab(mesh, base, end) <= corner)
            {
                return Err(format!(
                    "insufficient head or nut clearance for {:?} at {name:?}",
                    self.bolt
                )
                .into());
            }
        }
        if gap < p.clearance || !gap.is_finite() {
            return Err(format!(
                "insufficient radial clearance for {:?} at {nearest:?}: {:.6} mm",
                self.bolt,
                gap * 1000.
            )
            .into());
        }
        let mut result = json!({"clearanceMm":gap*1000.,"limitingPart":nearest,
            "protrusionMm":(tip-end)*1000.,"maxErrorMm":error*1000.});
        if let Some(recess) = &p.recess {
            result["recessClearanceMm"] = json!(recess.verify(p, s, panels, [bolt, nut])?);
        }
        Ok(result)
    }
}

pub(super) fn measure(
    p: &Pattern,
    plates: [usize; 2],
    pairs: &[[usize; 2]],
    meshes: &[&Mesh],
) -> Result<Value> {
    let decoded = import::glb(&glb::packed(meshes)?)?;
    let packed: Vec<_> = decoded.meshes.iter().collect();
    if p.recess.is_some() {
        for i in plates {
            super::recess::solid(meshes[i])?;
            let part = packed
                .iter()
                .find(|m| m.name == meshes[i].name)
                .ok_or("missing recessed panel")?;
            super::recess::solid(part)?;
        }
    }
    let mut side_gap = f64::INFINITY;
    let mut joints = Vec::new();
    let mut gap = f64::INFINITY;
    for (&seat, &[bolt, nut]) in p.seats.iter().zip(pairs) {
        let joint = Joint {
            pattern: p,
            seat,
            panels: plates.map(|i| meshes[i].name.as_str()),
            bolt: &meshes[bolt].name,
            nut: &meshes[nut].name,
        };
        let native = joint.measure(meshes)?;
        let delivered = joint.measure(&packed)?;
        for check in [&native, &delivered] {
            if let Some(g) = check["recessClearanceMm"].as_f64() {
                side_gap = side_gap.min(g);
            }
            gap = gap.min(check["clearanceMm"].as_f64().ok_or("invalid clearance")?);
        }
        joints.push(
            json!({"bolt":joint.bolt,"nut":joint.nut,"seatM":seat,"axis":p.axis,
            "native":native,"packed":delivered}),
        );
    }
    let mut result = json!({"count":pairs.len(),"gripMm":p.grip*1000.,"lengthMm":p.length*1000.,
        "protrusionMm":(p.length-p.grip-p.thickness)*1000.,"minClearanceMm":gap,"joints":joints});
    if let Some(recess) = &p.recess {
        result["recess"] = recess.report(p, side_gap);
    }
    Ok(result)
}
