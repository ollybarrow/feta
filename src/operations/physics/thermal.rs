use super::{
    index,
    linear::{connection, free_residual, Matrix},
    number, rows, Result, Solver,
};
use serde::Deserialize;
use serde_json::{json, Value};

pub(super) fn solver() -> Solver {
    let nodes = rows(
        2,
        128,
        json!({
            "fixedC":number(-273.15,1e5),"powerW":number(-1e9,1e9)
        }),
        &[],
    );
    let links = rows(
        1,
        512,
        json!({
            "a":index(),"b":index(),"resistanceKPerW":number(1e-9,1e9)
        }),
        &["a", "b", "resistanceKPerW"],
    );
    Solver {
        name:"simulate_thermal",
        description:"Solve steady temperatures and heat flow in a lumped thermal resistance network. Positive powerW heats a node, missing power means zero, and each connected group needs at least one fixedC boundary.",
        properties:json!({"nodes":nodes,"links":links,"maxTemperatureC":number(-273.15,1e5)}),
        required:&["nodes","links"],
        example:json!({
            "nodes":[{"fixedC":25},{"powerW":3},{"powerW":5}],
            "links":[{"a":1,"b":0,"resistanceKPerW":2},{"a":2,"b":1,"resistanceKPerW":3}],
            "maxTemperatureC":65
        }),
        solve
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Node {
    fixed_c: Option<f64>,
    #[serde(default)]
    power_w: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Link {
    a: usize,
    b: usize,
    resistance_k_per_w: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Model {
    nodes: Vec<Node>,
    links: Vec<Link>,
    max_temperature_c: Option<f64>,
}

fn solve(args: Value) -> Result<Value> {
    let model: Model = serde_json::from_value(args)?;
    let n = model.nodes.len();
    let anchor = model
        .nodes
        .iter()
        .find_map(|p| p.fixed_c)
        .ok_or("supply at least one node with fixedC")?;
    // Solve temperature changes relative to the first reservoir. This keeps
    // small differences resolvable even at high ambient temperature.
    let fixed: Vec<_> = model
        .nodes
        .iter()
        .map(|p| p.fixed_c.map(|t| t - anchor))
        .collect();
    let power: Vec<_> = model.nodes.iter().map(|p| p.power_w).collect();
    let mut k = Matrix::new(n);
    for link in &model.links {
        connection(n, link.a, link.b)?;
        k.add(1. / link.resistance_k_per_w, &[(link.a, 1.), (link.b, -1.)]);
    }
    let dt = k.solve(&power, &fixed)?;
    let mut balance: Vec<_> = power.iter().map(|p| -p).collect();
    let mut links = Vec::new();
    let mut scale = power.iter().map(|x| x.abs()).fold(1., f64::max);
    for link in model.links {
        let q = (dt[link.a] - dt[link.b]) / link.resistance_k_per_w;
        balance[link.a] += q;
        balance[link.b] -= q;
        scale = scale.max(q.abs());
        links.push(json!({"a":link.a,"b":link.b,"heatFlowW":q}));
    }
    let residual = free_residual(&balance, &fixed);
    if residual > scale * 1e-8 {
        return Err("thermal solution failed nodal heat balance".into());
    }
    let mut hottest = f64::NEG_INFINITY;
    let mut nodes = Vec::new();
    for (i, v) in dt.iter().enumerate() {
        let t = model.nodes[i].fixed_c.unwrap_or(v + anchor);
        if t < -273.15 {
            return Err("thermal model predicts a temperature below absolute zero".into());
        }
        hottest = hottest.max(t);
        let supply = if fixed[i].is_some() { balance[i] } else { 0. };
        nodes.push(json!({"temperatureC":t,"boundarySupplyW":supply}));
    }
    let over_limit = model
        .max_temperature_c
        .is_some_and(|limit| super::exceeds(hottest, limit));
    let failures: &[&str] = if over_limit { &["temperature"] } else { &[] };
    Ok(json!({
        "model":"steady_thermal_network","maxTemperatureC":hottest,
        "pass":!over_limit,"failures":failures,
        "nodes":nodes,"links":links,"residualW":residual,
        "assumptions":["Steady state and constant linear thermal resistances.",
            "Positive heatFlowW runs from a to b. Positive boundarySupplyW adds heat.",
            "No heat capacity or radiation. Temperature limit checked only when supplied."]
    }))
}
