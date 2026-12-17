use super::{
    animation, checks, json, motion, params, policy, project, Bindings, Input, Output, Rig, Value,
};

pub(super) fn solve(
    input: Input,
    spec: &Value,
    inputs: &Bindings,
    repair: bool,
) -> Result<Output<()>, String> {
    let Input {
        targets,
        base,
        triangles,
        count,
        profile,
        fbx_meshes,
    } = input;
    let mut raw = spec.clone();
    let obj = raw.as_object_mut().ok_or("expected plan object")?;
    let repairs: Vec<Bindings> = serde_json::from_value(obj.remove("repairs").unwrap_or(json!([])))
        .map_err(|e| format!("repairs: {e}"))?;
    if repairs.len() > 16 || repairs.iter().any(Bindings::is_empty) {
        return Err("expected at most 16 nonempty repairs".into());
    }
    let (initial, _) = params::resolve(&raw, inputs)?;
    let fixed = policy(&initial);
    motion(initial.clone())?.prepare()?;
    let mut attempts = vec![];
    let mut model = None;
    let mut plan = raw.clone();
    let n = if repair { repairs.len() } else { 0 };
    for i in 0..=n {
        let mut args = inputs.clone();
        if i > 0 {
            args.extend(repairs[i - 1].clone());
        }
        let (resolved, values) = params::resolve(&raw, &args)?;
        if policy(&resolved) != fixed {
            return Err(format!(
                "repair {i} changed more than key values or drive coefficients"
            ));
        }
        let p = motion(resolved)?;
        let rig = Rig::build(&targets, &p)?;
        let joints = rig.summary();
        let results = checks::run(&targets, base, &rig, &p.checks)?;
        let ok = joints.iter().chain(&results).all(|v| v["pass"] == true);
        attempts.push(
            json!({"pass":ok,"parameters":values,"overrides":args,"samples":rig.times.len(),
            "duration":p.duration,"fps":p.fps,"joints":joints,"checks":results}),
        );
        if ok {
            let times = rig.times.iter().map(|&t| t as f32).collect::<Vec<_>>();
            let tracks = rig.states.into_iter().map(|s| s.track).collect::<Vec<_>>();
            model = Some(match fbx_meshes {
                Some(meshes) => crate::exchange::animated_fbx(meshes, &p.name, &times, &tracks)?,
                None => animation::encode(base, &p.name, &times, &tracks)?,
            });
            for (k, v) in args {
                plan["parameters"][k] = json!(v);
            }
            break;
        }
    }
    if model.is_some()
        && serde_json::to_vec(&plan).map_err(|e| e.to_string())?.len() as u64
            > project::MAX_PROJECT_INPUT
    {
        return Err("accepted motion plan exceeds replay limit of 16 MiB".into());
    }
    let report = json!({"pass":model.is_some(),"repaired":model.is_some() && attempts.len()>1,
        "profile":profile,"triangles":triangles,"parts":count,
        "bytes":model.as_ref().map(Vec::len),"attempts":attempts});
    Ok(Output {
        report,
        model,
        plan,
        snapshot: (),
    })
}
