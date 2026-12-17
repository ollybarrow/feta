use super::{json, operations, Case, Fault, Generator, Session};

pub(super) fn clearance(g: &mut Generator) -> Result<Case, Fault> {
    let x = g.between(42, 60);
    let z = g.between(32, 54);
    let tool = "measure_between";
    let mut session = Session::default();
    session.load(serde_json::from_value(json!({"version":1,"name":"Fixture","parts":[
        {"name":"base","shape":{"type":"box","size":[0.06,0.02,0.04]}},
        {"name":"cap","shape":{"type":"box","size":[0.02,0.01,0.02],"center":[x as f64/1000.,0,z as f64/1000.]}}
    ]}))?)?;
    let result = operations::run(&mut session, tool, json!({"a":"base","b":"cap"}))?;
    let gap = result["distance"]
        .as_f64()
        .ok_or("benchmark clearance unavailable")?
        * 1000.;
    Ok(Case{id:"clearance",tool,
        prompt:format!("Two axis-aligned boxes have XYZ sizes [60,20,40] and [20,10,20] mm and centres [0,0,0] and [{x},0,{z}] mm. Find their shortest Euclidean surface gap in mm."),
        answers:json!({"gapMm":gap})})
}

pub(super) fn beam(g: &mut Generator) -> Result<Case, Fault> {
    let span = g.between(180, 240);
    let load = g.between(8, 20);
    let tool = "simulate_load";
    for depth in 3..=16 {
        let mut session = Session::default();
        session.put(serde_json::from_value(
            json!({"name":"bar","shape":{"type":"box",
            "size":[span as f64/1000.,depth as f64/1000.,0.01]}}),
        )?)?;
        let result = operations::run(
            &mut session,
            tool,
            json!({"part":"bar","spanAxis":"x","loadAxis":"y",
            "support":"fixed_min","loads":[{"at":1,"forceN":-(load as i32)}],"material":"aluminum_6061_t6","maxDeflectionMm":1}),
        )?;
        if result["pass"] == true {
            return Ok(Case{id:"beam",tool,
                prompt:format!("Select the lightest integer vertical depth from 3 to 16 mm for a solid rectangular cantilever of width 10 mm and length {span} mm with {load} N downward tip load. Limit tip deflection to 1 mm and require safety factor 2 against 276 MPa yield. Use linear Euler-Bernoulli bending, E=69000 MPa, ignore self-weight. Give depth and absolute tip deflection in mm."),
                answers:json!({"depthMm":depth,"deflectionMm":result["maxDeflectionMm"]})});
        }
    }
    Err("benchmark beam has no solution".into())
}
