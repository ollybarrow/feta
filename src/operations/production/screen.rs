use super::{Fault, Session};
use crate::{
    manufacture,
    model::{
        math::{cross, sub, unit},
        Mesh, Sections, Shape,
    },
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashSet;

#[derive(PartialEq, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Process {
    Fdm,
    Laser,
    SheetMetal,
    Cnc,
    InjectionMoulding,
}

impl Process {
    pub(super) fn flat(self) -> bool {
        matches!(self, Self::Laser | Self::SheetMetal)
    }
}

pub(super) struct Rules {
    pub process: Process,
    wall: f64,
    overhang: f64,
    stock: Option<f64>,
    draft: f64,
    blank: Option<[f64; 3]>,
}

impl Rules {
    pub(super) fn new(args: &Value) -> Result<Self, Fault> {
        let process = args
            .get("process")
            .map(Process::deserialize)
            .transpose()?
            .unwrap_or(Process::Fdm);
        let wall = args["minWallMm"].as_f64().unwrap_or(0.8);
        let stock = args["stockThicknessMm"].as_f64();
        if stock.is_some() && !process.flat() {
            return Err("stockThicknessMm is for sheet_metal or laser only".into());
        }
        if stock.is_some_and(|v| v < wall) {
            return Err("stockThicknessMm must meet minWallMm".into());
        }
        if args.get("overhangDeg").is_some() && process != Process::Fdm {
            return Err("overhangDeg applies only to fdm".into());
        }
        if args.get("minDraftDeg").is_some() && process != Process::InjectionMoulding {
            return Err("minDraftDeg applies only to injection_moulding".into());
        }
        let draft = args["minDraftDeg"].as_f64().unwrap_or(1.);
        let overhang = if process == Process::Fdm {
            args["overhangDeg"].as_f64().unwrap_or(45.)
        } else {
            90.
        };
        let blank = args
            .get("maxBlankMm")
            .map(<[f64; 3]>::deserialize)
            .transpose()?;
        Ok(Self {
            process,
            wall,
            overhang,
            stock,
            draft,
            blank,
        })
    }

    // Face normals are a necessary, local accessibility check. They do not
    // trace a tool, prove tool clearance or verify a parting surface.
    fn check_faces(&self, m: &Mesh, b: Envelope, issues: &mut Vec<Value>) {
        if self.process == Process::Fdm {
            return;
        }
        let angle = (self.draft - 0.001).max(0.).to_radians().sin();
        let mut flat = true;
        let mut undercut = false;
        let mut draft = true;
        let tol = ((b.high[1] - b.low[1]) * 1e-6).max(1e-10);
        for f in m.indices.as_chunks::<3>().0 {
            let p = f.map(|i| m.positions[i as usize].map(f64::from));
            let bottom = p.iter().all(|v| v[1] <= b.low[1] + tol);
            let top = p.iter().all(|v| v[1] >= b.high[1] - tol);
            if top || bottom {
                continue;
            }
            let n =
                unit(cross(sub(p[1], p[0]), sub(p[2], p[0]))).expect("validated scene triangle");
            if n[1].abs() > 1e-7 {
                flat = false;
            }
            if n[1] < -1e-7 {
                undercut = true;
            }
            if n[1] < angle && n[1] >= -1e-7 {
                draft = false;
            }
        }
        if self.process.flat() {
            if !flat {
                issues.push(json!("non_prismatic_blank"));
            }
            if self
                .stock
                .is_some_and(|v| (b.size_mm()[1] - v).abs() > 0.001)
            {
                issues.push(json!("stock_thickness"));
            }
        } else {
            if undercut {
                issues.push(json!("undercut_from_y"));
            }
            if self.process == Process::InjectionMoulding && !draft {
                issues.push(json!("insufficient_draft"));
            }
        }
    }

    pub(super) fn report(&self, s: &Session) -> Result<Value, Fault> {
        let mut report = manufacture::screen(s, self.wall, self.overhang)?;
        let mut count = 0;
        for (m, p) in s
            .meshes()
            .into_iter()
            .zip(report["parts"].as_array_mut().unwrap())
        {
            let bounds = Envelope::of(m);
            let size = bounds.size_mm();
            p["sizeMm"] = json!(size);
            let issues = p["issues"].as_array_mut().unwrap();
            if self
                .blank
                .is_some_and(|b| (0..3).any(|i| size[i] > b[i] + 0.001))
            {
                issues.push(json!("blank_envelope"));
            }
            self.check_faces(m, bounds, issues);
            count += issues.len();
            p["pass"] = json!(issues.is_empty());
        }
        report["pass"] = json!(count == 0);
        report["issueCount"] = json!(count);
        report["maxBlankMm"] = json!(self.blank);
        if self.process.flat() {
            report["stockThicknessMm"] = json!(self.stock);
        }
        if self.process == Process::InjectionMoulding {
            report["minDraftDeg"] = json!(self.draft);
        }
        report["limitations"]=json!(match self.process {
            Process::Fdm=>"Sampled thickness and overhangs against a common bed. Check the final slicing and part placement.",
            Process::Cnc=>"Local visible-side normals for a single +Y approach. Verify tool reach, radii, clamping and clearances.",
            Process::InjectionMoulding=>"Single +Y pull with the minimum-Y face on the parting plane. Verify release, fill, cooling and shrinkage.",
            _=>"Flat blanks in XZ, thickness along Y. Verify developments, internal radii, cut paths, kerf and nesting."
        });
        Ok(report)
    }
}

#[derive(Clone, Copy)]
struct Envelope {
    low: [f64; 3],
    high: [f64; 3],
}

impl Envelope {
    fn of(m: &Mesh) -> Self {
        let mut low = [f64::INFINITY; 3];
        let mut high = [f64::NEG_INFINITY; 3];
        for &i in &m.indices {
            let p = m.positions[i as usize];
            for dim in 0..3 {
                low[dim] = low[dim].min(f64::from(p[dim]));
                high[dim] = high[dim].max(f64::from(p[dim]));
            }
        }
        Self { low, high }
    }

    fn size_mm(self) -> [f64; 3] {
        sub(self.high, self.low).map(|v| v * 1000.)
    }

    fn overlaps(&self, b: &Self) -> bool {
        (0..3).all(|i| self.low[i] < b.high[i] && b.low[i] < self.high[i])
    }
}

// Exact linear taper. Retain the lower face datum. Loops wind toward +Y.
fn drafted(center: [f64; 3], size: [f64; 3], inset: f64) -> Shape {
    let [x, y, z] = center;
    let [w, h, d] = size.map(|v| v * 0.5);
    let ring = |a: f64, b: f64, at: f64| {
        vec![
            [x - a, at, z - b],
            [x - a, at, z + b],
            [x + a, at, z + b],
            [x + a, at, z - b],
        ]
    };
    Shape::SectionLoft(Sections {
        sections: vec![ring(w, d, y - h), ring(w - inset, d - inset, y + h)],
        cap_start: true,
        cap_end: true,
        flat_sides: true,
    })
}

pub(super) fn optimise(input: &Session, rules: &Rules, a: &Value) -> Result<Value, Fault> {
    let mut proposed = input.scene();
    let mut locks = HashSet::new();
    for name in a["lockedParts"].as_array().into_iter().flatten() {
        let name = name.as_str().ok_or("lockedParts requires names")?;
        if !locks.insert(name) || !proposed.parts.iter().any(|p| p.name == name) {
            return Err(format!("unknown or repeated locked part {name:?}").into());
        }
    }
    let max_change = a["maxChangeMm"].as_f64().unwrap_or(2.);
    let before = rules.report(input)?;
    let mut changes = Vec::new();
    let mut blocked = Vec::new();
    let mut bounds: Vec<_> = input.meshes().into_iter().map(Envelope::of).collect();
    for (i, part) in proposed.parts.iter_mut().enumerate() {
        if before["parts"][i]["pass"] == true {
            continue;
        }
        if locks.contains(part.name.as_str()) {
            blocked.push(json!({"part":part.name,"reason":"locked"}));
            continue;
        }
        let Shape::Box {
            center: mut c,
            size,
        } = part.shape
        else {
            blocked.push(json!({"part":part.name,"reason":"requires_manual_edit"}));
            continue;
        };
        let mut target = size.map(|v| v.max(rules.wall / 1000.));
        if let Some(gauge) = rules.stock {
            target[1] = gauge / 1000.;
        }
        let inset = if rules.process == Process::InjectionMoulding {
            target[1] * rules.draft.to_radians().tan()
        } else {
            0.
        };
        for dim in [0, 2] {
            target[dim] = target[dim].max(rules.wall / 1000. + 2. * inset);
        }
        let top = [target[0] - 2. * inset, target[1], target[2] - 2. * inset];
        let delta = (0..3)
            .map(|axis| {
                (size[axis] - target[axis])
                    .abs()
                    .max((size[axis] - top[axis]).abs())
            })
            .fold(0., f64::max)
            * 1000.;
        if delta < 1e-9 || delta > max_change + 1e-9 {
            let reason = if delta < 1e-9 {
                "requires_manual_edit"
            } else {
                "change_limit"
            };
            blocked.push(json!({"part":part.name,"reason":reason,"requiredChangeMm":delta}));
            continue;
        }
        c[1] += (target[1] - size[1]) / 2.;
        let next = if inset == 0. {
            Shape::Box {
                center: c,
                size: target,
            }
        } else {
            drafted(c, target, inset)
        };
        let mut candidate = part.clone();
        candidate.shape = next;
        let envelope = Envelope::of(&crate::model::generate(&candidate)?);
        if bounds
            .iter()
            .enumerate()
            .any(|(j, other)| i != j && envelope.overlaps(other))
        {
            blocked.push(json!({"part":part.name,"reason":"overlapping_bounds"}));
            continue;
        }
        bounds[i] = envelope;
        *part = candidate;
        changes.push(json!({"part":part.name,"beforeMm":size.map(|v|v*1000.),
            "baseMm":target.map(|v|v*1000.),"topMm":top.map(|v|v*1000.),"draftInsetMm":inset*1000.}));
    }
    let mut candidate = Session::default();
    candidate.load(proposed)?;
    let mut after = rules.report(&candidate)?;
    // Do not exchange a known issue for a different one, even if the total
    // score improves. Expanding a dimension can create a new blank violation.
    let worsened = after["parts"]
        .as_array()
        .unwrap()
        .iter()
        .enumerate()
        .any(|(i, p)| {
            p["issues"].as_array().unwrap().iter().any(|issue| {
                !before["parts"][i]["issues"]
                    .as_array()
                    .unwrap()
                    .contains(issue)
            })
        });
    let accept = !worsened && after["issueCount"].as_u64() < before["issueCount"].as_u64();
    let result = if accept {
        &candidate
    } else {
        if !changes.is_empty() {
            blocked.push(
                json!({"reason":"failed_recheck","attempts":changes,"issues":after["parts"]}),
            );
            changes.clear();
        }
        after = before.clone();
        input
    };
    let scene = result.scene();
    if serde_json::to_vec(&scene)?.len() > crate::protocol::MAX_INPUT - 1024 {
        return Err("optimised scene exceeds the load request limit".into());
    }
    Ok(
        json!({"process":a["process"].as_str().unwrap_or("fdm"),"pass":after["pass"],
        "before":before,"reports":after,"changes":changes,"blocked":blocked,"scene":scene}),
    )
}
