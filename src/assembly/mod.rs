//! Directed rigid mates. Resolve every reference before its dependants and
//! allocate each degree of freedom only once, even across a rigid group.
mod pose;
#[cfg(test)]
mod tests;
use crate::{
    model::{
        self,
        math::{add, scale, sub, unit, V},
        Mesh, Part, Scene, Shape,
    },
    session::Session,
};
use pose::Pose;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Plan {
    version: u32,
    #[serde(default)]
    groups: BTreeMap<String, Vec<String>>,
    mates: Vec<Mate>,
    #[serde(default)]
    explode_mm: BTreeMap<String, V>,
    tolerance_mm: Option<f64>,
}

#[derive(Deserialize)]
struct Mate {
    target: String,
    reference: String,
    #[serde(flatten)]
    relation: Relation,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
enum Relation {
    Face {
        face: Face,
        against: Face,
        #[serde(default)]
        gap_mm: f64,
    },
    Align {
        axis: Axis,
        #[serde(default)]
        offset_mm: f64,
    },
    Concentric {
        axis: Axis,
    },
    Snap {
        #[serde(default)]
        at_mm: V,
        #[serde(default)]
        reference_at_mm: V,
        #[serde(default)]
        rotation_deg: V,
    },
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Axis {
    X,
    Y,
    Z,
}

#[derive(Clone, Copy, Deserialize)]
enum Face {
    #[serde(rename = "-x")]
    Left,
    #[serde(rename = "+x")]
    Right,
    #[serde(rename = "-y")]
    Bottom,
    #[serde(rename = "+y")]
    Top,
    #[serde(rename = "-z")]
    Back,
    #[serde(rename = "+z")]
    Front,
}

#[derive(Clone, Copy)]
struct Bounds {
    ends: [V; 2],
    // Native turn axis. A sampled odd-sided cylinder's box centre can be
    // several tenths of a millimetre away from its actual centreline.
    lathe: Option<(V, V)>,
}

impl Bounds {
    fn of(part: &Part, mesh: &Mesh) -> Self {
        let mut bounds = Self {
            ends: [[f64::INFINITY; 3], [f64::NEG_INFINITY; 3]],
            lathe: None,
        };
        for &i in &mesh.indices {
            let point = mesh.positions[i as usize].map(|v| f64::from(v) * 1000.);
            for (k, x) in point.into_iter().enumerate() {
                bounds.ends[0][k] = bounds.ends[0][k].min(x);
                bounds.ends[1][k] = bounds.ends[1][k].max(x);
            }
        }
        if let Shape::Lathe(spec) = &part.shape {
            bounds.lathe = unit(spec.axis).map(|a| (scale(spec.origin, 1000.), a));
        }
        bounds
    }

    fn center(self) -> V {
        scale(add(self.ends[0], self.ends[1]), 0.5)
    }

    fn axis(self, i: usize) -> Result<V, String> {
        match self.lathe {
            None => Ok(self.center()),
            Some((p, a)) if a[i].abs() > 1. - 1e-12 => Ok(p),
            _ => {
                Err("concentric requires parallel lathe axes along the selected world axis".into())
            }
        }
    }

    fn extend(mut self, other: Self) -> Self {
        for i in 0..3 {
            self.ends[0][i] = self.ends[0][i].min(other.ends[0][i]);
            self.ends[1][i] = self.ends[1][i].max(other.ends[1][i]);
        }
        self.lathe = None;
        self
    }
}

type Measured = BTreeMap<String, Bounds>;

fn measure_group(parts: &[String], measured: &Measured) -> Bounds {
    parts[1..]
        .iter()
        .fold(measured[&parts[0]], |bounds, p| bounds.extend(measured[p]))
}

impl Mate {
    fn axes(&self) -> [bool; 3] {
        match self.relation {
            Relation::Face { face, .. } => std::array::from_fn(|i| i == face as usize / 2),
            Relation::Align { axis, .. } => std::array::from_fn(|i| i == axis as usize),
            Relation::Concentric { axis } => std::array::from_fn(|i| i != axis as usize),
            Relation::Snap { .. } => [true; 3],
        }
    }

    fn translation(&self, measured: &Measured) -> Result<V, String> {
        let a = measured[&self.target];
        let b = measured[&self.reference];
        let mut delta = [0.; 3];
        match self.relation {
            Relation::Face {
                face,
                against,
                gap_mm,
            } => {
                let (f, g) = (face as usize, against as usize);
                if f ^ 1 != g || gap_mm < 0. {
                    return Err("face mate needs opposing normals and a nonnegative gap_mm".into());
                }
                let i = f / 2;
                let sign = if g % 2 == 1 { 1. } else { -1. };
                delta[i] = b.ends[g % 2][i] + sign * gap_mm - a.ends[f % 2][i];
            }
            Relation::Align { axis, offset_mm } => {
                let i = axis as usize;
                delta[i] = b.center()[i] + offset_mm - a.center()[i];
            }
            Relation::Concentric { axis } => {
                let i = axis as usize;
                delta = sub(b.axis(i)?, a.axis(i)?);
                delta[i] = 0.;
            }
            Relation::Snap { .. } => unreachable!("snap uses a full rigid pose"),
        }
        Ok(delta)
    }
}

struct Bodies {
    members: BTreeMap<String, Vec<String>>,
    owner: BTreeMap<String, String>,
    indices: BTreeMap<String, usize>,
}

impl Bodies {
    fn new(scene: &Scene, groups: BTreeMap<String, Vec<String>>) -> Result<Self, String> {
        let indices: BTreeMap<_, _> = scene
            .parts
            .iter()
            .enumerate()
            .map(|(i, p)| (p.name.clone(), i))
            .collect();
        let mut owner = BTreeMap::new();
        let mut members = groups;
        for (group, parts) in &members {
            if !model::valid_name(group) || parts.is_empty() || indices.contains_key(group) {
                return Err(format!("invalid, empty or ambiguous group {group:?}"));
            }
            owner.insert(group.clone(), group.clone());
            for p in parts {
                if !indices.contains_key(p) {
                    return Err(format!("group {group:?} references unknown part {p:?}"));
                }
                if owner.insert(p.clone(), group.clone()).is_some() {
                    return Err(format!("part {p:?} cannot appear twice in rigid groups"));
                }
            }
        }
        for p in indices.keys() {
            if !owner.contains_key(p) {
                members.insert(p.clone(), vec![p.clone()]);
                owner.insert(p.clone(), p.clone());
            }
        }
        Ok(Self {
            members,
            owner,
            indices,
        })
    }

    fn resolve(&self, name: &str) -> Result<&str, String> {
        self.owner
            .get(name)
            .map(String::as_str)
            .ok_or_else(|| format!("unknown assembly part or group {name:?}"))
    }
}

pub fn solve(base: &Session, plan: &Value) -> Result<(Scene, Value), String> {
    let raw = plan;
    let plan: Plan =
        serde_json::from_value(plan.clone()).map_err(|e| format!("assembly plan: {e}"))?;
    let tolerance = plan.tolerance_mm.unwrap_or(0.001);
    if plan.version != 1
        || !(1..=1536).contains(&plan.mates.len())
        || !(1e-7..=1.).contains(&tolerance)
    {
        return Err("expected version 1, 1..1536 mates and tolerance_mm in 0.0000001..1".into());
    }
    let mut scene = base.scene();
    let meshes = base.meshes();
    let bodies = Bodies::new(&scene, plan.groups)?;
    let mut measured: Measured = scene
        .parts
        .iter()
        .zip(&meshes)
        .map(|(p, m)| (p.name.clone(), Bounds::of(p, m)))
        .collect();
    for (name, parts) in &bodies.members {
        measured.insert(name.clone(), measure_group(parts, &measured));
    }
    let initial = measured.clone();
    let mut pending = BTreeMap::<&str, Vec<usize>>::new();
    for (i, m) in plan.mates.iter().enumerate() {
        let target = bodies.resolve(&m.target)?;
        if target == bodies.resolve(&m.reference)? {
            return Err(format!(
                "mate {} references its own rigid body {target:?}",
                i + 1
            ));
        }
        let rules = pending.entry(target).or_default();
        if rules.iter().any(|&n| {
            plan.mates[n]
                .axes()
                .iter()
                .zip(m.axes())
                .any(|(a, b)| *a && b)
        }) {
            return Err(format!("mate {} overconstrains {target:?}", i + 1));
        }
        rules.push(i);
    }
    let mut offsets = BTreeMap::new();
    for (name, v) in &plan.explode_mm {
        let body = bodies.resolve(name)?;
        if !pending.contains_key(body) || offsets.insert(body, *v).is_some() {
            return Err(format!(
                "explode_mm requires a moving body named only once: {name:?}"
            ));
        }
    }
    let fixed: Vec<_> = bodies
        .members
        .keys()
        .filter(|k| !pending.contains_key(k.as_str()))
        .collect();
    let mut poses = BTreeMap::new();
    let mut steps = vec![];
    let mut results = vec![Value::Null; plan.mates.len()];
    let mut baked = vec![];
    let mut max_residual = 0_f64;
    while !pending.is_empty() {
        let body = pending
            .iter()
            .find(|(_, rules)| {
                rules.iter().all(|&i| {
                    !pending.contains_key(bodies.owner[&plan.mates[i].reference].as_str())
                })
            })
            .map(|(&body, _)| body)
            .ok_or_else(|| format!("cycle in assembly mates among {:?}", pending.keys()))?;
        let rules = pending.remove(body).unwrap();
        let parts = &bodies.members[body];
        let mut references = BTreeSet::new();
        let mut pose = Pose::IDENTITY;
        let mut snap = None;
        for &index in &rules {
            let m = &plan.mates[index];
            let parent = bodies.resolve(&m.reference)?;
            references.insert(parent);
            if let Relation::Snap {
                at_mm,
                reference_at_mm,
                rotation_deg,
            } = m.relation
            {
                let reference = poses.get(parent).copied().unwrap_or(Pose::IDENTITY);
                let src = add(initial[&m.target].center(), at_mm);
                let dst = reference.point(add(initial[&m.reference].center(), reference_at_mm));
                pose = reference.rotated(rotation_deg);
                pose.offset = sub(dst, pose.vector(src));
                snap = Some((src, dst));
            } else {
                let delta = m
                    .translation(&measured)
                    .map_err(|e| format!("mate {}: {e}", index + 1))?;
                pose.offset = add(pose.offset, delta);
            }
        }
        if !pose.offset.into_iter().all(|x| x.abs() <= 2e12) {
            return Err(format!("translation of {body:?} exceeds model bounds"));
        }
        for p in parts {
            let i = bodies.indices[p];
            let part = &mut scene.parts[i];
            if pose.apply(part, meshes[i]) {
                baked.push(p);
            }
            measured.insert(p.clone(), Bounds::of(part, &model::generate(part)?));
        }
        measured.insert(body.to_owned(), measure_group(parts, &measured));
        for &index in &rules {
            let m = &plan.mates[index];
            let delta = if let Some((src, dst)) = snap {
                // A datum may be off the surface. Recheck the assembled
                // point at the precision of the generated mesh.
                sub(
                    pose.point(src)
                        .map(|v| f64::from((v / 1000.) as f32) * 1000.),
                    dst,
                )
            } else {
                m.translation(&measured)?
            };
            let residual = delta[0].hypot(delta[1]).hypot(delta[2]);
            if !residual.is_finite() || residual > tolerance {
                return Err(format!(
                    "mate {} on {body:?} residual {residual} mm exceeds {tolerance} mm",
                    index + 1
                ));
            }
            max_residual = max_residual.max(residual);
            results[index] =
                json!({"mate":raw["mates"][index],"residual_mm":residual,"step":steps.len()+1});
        }
        poses.insert(body, pose);
        let references: Vec<_> = references.into_iter().collect();
        let instruction = format!("Place {body} relative to {}.", references.join(", "));
        steps.push(json!({
            "target": body,
            "parts": parts,
            "references": references,
            "instruction": instruction,
            "offset_mm": pose.offset,
            "axes": pose.axes,
            "explode_mm": offsets.get(body).copied().unwrap_or_default(),
            "mate_numbers": rules.iter().map(|i| i + 1).collect::<Vec<_>>()
        }));
    }
    let warnings: Vec<_> = baked
        .iter()
        .map(|name| format!("Converted {name:?} to an indexed mesh to preserve its rotation."))
        .collect();
    let report = json!({
        "pass": true,
        "warnings": warnings,
        "fixed": fixed,
        "steps": steps,
        "mates": results,
        "max_residual_mm": max_residual,
        "tolerance_mm": tolerance,
        "converted_to_mesh": baked
    });
    Ok((scene, report))
}

/// Explode a solved assembly without mutating its in-use position.
pub fn exploded(scene: &Scene, report: &Value) -> Result<Option<Scene>, String> {
    let mut offsets = BTreeMap::new();
    for step in report["steps"]
        .as_array()
        .ok_or("assembly report needs steps")?
    {
        let shift: V =
            serde_json::from_value(step["explode_mm"].clone()).map_err(|e| e.to_string())?;
        if shift == [0.; 3] {
            continue;
        }
        for part in step["parts"]
            .as_array()
            .ok_or("assembly step needs parts")?
        {
            let name = part.as_str().ok_or("expected part name")?;
            if offsets.insert(name, shift).is_some() {
                return Err(format!("duplicate exploded part {name:?}"));
            }
        }
    }
    if offsets.is_empty() {
        return Ok(None);
    }
    let mut result = scene.clone();
    for part in &mut result.parts {
        if let Some(shift) = offsets.remove(part.name.as_str()) {
            Pose::translate(part, shift);
            model::generate(part)?;
        }
    }
    if !offsets.is_empty() {
        return Err(format!("unknown exploded parts {:?}", offsets.keys()));
    }
    Ok(Some(result))
}

/// Render user-controlled names as escaped text, never as raw Markdown.
pub fn instructions(report: &Value) -> String {
    use std::fmt::Write;
    fn escape(s: &str) -> String {
        let mut out = String::new();
        for c in s.chars() {
            if c.is_ascii_punctuation() {
                out.push('\\');
            }
            out.push(c);
        }
        out
    }
    let names = |v: &Value| {
        v.as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(escape)
            .collect::<Vec<_>>()
            .join(", ")
    };
    let mut md = format!(
        "# Assembly sequence\n\nKeep {} fixed. Move each listed set of parts together. \
         Dimensions are in millimetres.\n\n",
        names(&report["fixed"])
    );
    for (i, step) in report["steps"].as_array().into_iter().flatten().enumerate() {
        writeln!(
            md,
            "## {}. {}\n\nPlace {} relative to {}.\n",
            i + 1,
            escape(step["target"].as_str().unwrap_or_default()),
            names(&step["parts"]),
            names(&step["references"])
        )
        .unwrap();
        for item in report["mates"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|v| v["step"] == i + 1)
        {
            let rule = &item["mate"];
            let name = |field: &str| escape(rule[field].as_str().unwrap_or_default());
            let mm = |field: &str| rule[field].as_f64().unwrap_or_default();
            let a = name("target");
            let b = name("reference");
            let axis = name("axis");
            let vector = |field: &str| {
                let [x, y, z] =
                    serde_json::from_value::<V>(rule[field].clone()).unwrap_or_default();
                format!("({x}, {y}, {z})")
            };
            match rule["type"].as_str() {
                Some("face") => writeln!(
                    md,
                    "- Mate {a} face {} to {b} face {} with a {} mm gap.",
                    name("face"),
                    name("against"),
                    mm("gap_mm")
                ),
                Some("concentric") => writeln!(md, "- Centre {a} on the {axis} axis through {b}."),
                Some("align") => writeln!(
                    md,
                    "- Align the centre of {a} with {b} on {axis}, offset by {} mm.",
                    mm("offset_mm")
                ),
                Some("snap") => writeln!(
                    md,
                    "- Rotate {a} by {} degrees about X, Y, Z in the frame of {b}. \
                         Snap its datum {} to {} on {b}.",
                    vector("rotation_deg"),
                    vector("at_mm"),
                    vector("reference_at_mm")
                ),
                _ => continue,
            }
            .unwrap();
        }
        md.push('\n');
    }
    md.push_str("Check the fit, clearances and insertion path before physical assembly. This sequence orders the mates by dependency.\n");
    md
}
