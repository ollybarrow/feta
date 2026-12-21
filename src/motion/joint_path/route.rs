//! Connect required poses independently. Never shortcut through a timed stop.
use super::{search, space::Space, world::World, Ease, Pose, Request};
use crate::motion::{checks, editor, review::samples, Plan, Targets};
use serde_json::{json, Value};

fn append(
    keys: &mut Vec<(f64, Pose)>,
    end: f64,
    path: &[Pose],
    space: &Space,
) -> Result<(), String> {
    let start = keys.last().unwrap().0;
    let lengths: Vec<_> = path
        .windows(2)
        .map(|p| search::distance(&p[0], &p[1], &space.bounds))
        .collect();
    let total = lengths.iter().sum::<f64>();
    let mut elapsed = 0.;
    for (i, pair) in path.windows(2).enumerate() {
        elapsed += lengths[i];
        let t = keys.last().unwrap().0;
        let finish = if i + 2 == path.len() {
            end
        } else {
            start + (end - start) * (elapsed / total)
        };
        let [a, b] = [space.values(&pair[0])?, space.values(&pair[1])?];
        // Even a short detour may contain a long rotation on a driven hinge.
        let turn = space
            .axes
            .iter()
            .enumerate()
            .filter(|(_, axis)| axis.hinge)
            .map(|(j, _)| (a[j] - b[j]).abs())
            .fold(0., f64::max);
        let n = (turn / 120.).ceil().max(1.) as usize;
        if n > 4096 - keys.len() {
            return Err("reduce joint travel or route complexity".into());
        }
        for k in 1..n {
            let u = k as f64 / n as f64;
            keys.push((
                t + (finish - t) * u,
                pair[0]
                    .iter()
                    .zip(&pair[1])
                    .map(|(x, y)| x + (y - x) * u)
                    .collect(),
            ));
        }
        keys.push((finish, pair[1].clone()));
    }
    Ok(())
}

pub(super) struct Path {
    pub keys: Vec<(f64, Pose)>,
    pub stops: Vec<usize>,
}

pub(super) fn plan_path(
    world: &mut World,
    stops: &[(f64, Pose)],
    r: &Request,
    report: &mut Value,
) -> Result<Option<Path>, String> {
    for (i, (t, q)) in stops.iter().enumerate() {
        if !world.valid(q)? {
            report["status"] = json!("blocked");
            report["blocked"] = json!({"stop":i,"time":t,"witness":world.witness});
            return Ok(None);
        }
    }
    let mut keys = vec![stops[0].clone()];
    let bounds = world.space.bounds.clone();
    let mut detours = 0;
    let mut indices = vec![0];
    for w in stops.windows(2) {
        let [(start, a), (end, b)] = [&w[0], &w[1]];
        let mut leg = json!({"start":start,"end":end,"direct":true});
        let path = if world.edge(a, b)? {
            Some(vec![a.clone(), b.clone()])
        } else {
            detours += 1;
            leg["direct"] = json!(false);
            leg["obstruction"] = world.witness.take();
            if bounds.iter().filter(|[lo, hi]| hi > lo).count() < 2 {
                None
            } else {
                search::connect(a, b, &bounds, r.iterations, |x, y| world.edge(x, y))?
            }
        };
        let legs = report["legs"].as_array_mut().unwrap();
        let Some(path) = path else {
            legs.push(leg);
            report["status"] = json!("exhausted");
            return Ok(None);
        };
        leg["via"] = json!(path.len() - 2);
        legs.push(leg);
        append(&mut keys, *end, &path, &world.space)?;
        indices.push(keys.len() - 1);
    }
    if keys.len() * r.controls.len() > 40_000 {
        return Err("joint path exceeds 40000 control keys".into());
    }
    report["status"] = json!(if detours == 0 { "direct" } else { "routed" });
    report["keyCount"] = json!(keys.len());
    Ok(Some(Path {
        keys,
        stops: indices,
    }))
}

pub(super) fn direct(
    source: &Targets,
    plan: &Plan,
    raw: Value,
    stops: &[(f64, Pose)],
    space: &Space,
    r: &Request,
) -> Result<Value, String> {
    let mut keys = vec![stops[0].clone()];
    for w in stops.windows(2) {
        append(&mut keys, w[1].0, &[w[0].1.clone(), w[1].1.clone()], space)?;
    }
    Ok(program(source, plan, raw, keys, r)?.0)
}

fn program(
    source: &Targets,
    plan: &Plan,
    mut raw: Value,
    keys: Vec<(f64, Pose)>,
    r: &Request,
) -> Result<(Value, Plan, crate::motion::Rig), String> {
    if r.timing.is_some() {
        raw["duration"] = json!(keys.last().unwrap().0);
    }
    for (i, j) in plan.joints.iter().enumerate() {
        if let Some(k) = r.controls.iter().position(|id| *id == j.id) {
            let track: Vec<_> = keys.iter().map(|(time, q)| [*time, q[k]]).collect();
            raw["joints"][i]["keys"] = json!(track);
            raw["joints"][i]["ease"] = json!(if r.ease == Ease::Smooth {
                "smooth"
            } else {
                "linear"
            });
        }
    }
    let (_, applied, rig) = editor::prepare(source, raw.clone())?;
    // A pair of nearby times can round to one glTF float. If a waypoint
    // disappears, playback could cut across an unchecked corner.
    for (time, _) in keys {
        let i = rig.times.partition_point(|t| *t < time);
        if rig.times.get(i) != Some(&time) {
            return Err("joint route key lost at glTF time precision".into());
        }
    }
    if let Some(goals) = &r.goals {
        goals.verify(&rig)?;
    }
    Ok((raw, applied, rig))
}

pub(super) fn bake(
    source: &Targets,
    bytes: &[u8],
    plan: &Plan,
    raw: Value,
    keys: Vec<(f64, Pose)>,
    r: &Request,
    report: &mut Value,
) -> Result<Option<Value>, String> {
    let (raw, applied, rig) = program(source, plan, raw, keys, r)?;
    let check = |rig: &crate::motion::Rig| checks::run(source, bytes, rig, &applied.checks);
    let original = check(&rig)?;
    let playback = samples::refine(&applied, rig, r.substeps)?;
    let results = if r.substeps == 1 {
        original.clone()
    } else {
        check(&playback)?
    };
    let pass = results.iter().chain(&original).all(|v| v["pass"] == true);
    report["playback"] = json!({"samples":playback.times.len(),"checks":results});
    if !pass {
        report["status"] = json!("checks_failed");
        report["bakedChecks"] = json!(original);
    }
    Ok(pass.then_some(raw))
}
