use super::{
    index,
    linear::{connection, free_residual, Matrix},
    number, rows, Result, Solver,
};
use serde::Deserialize;
use serde_json::{json, Value};

pub(super) fn solver() -> Solver {
    let pair = |items: Value| json!({"type":"array","minItems":2,"maxItems":2,"items":items});
    let nodes = rows(
        2,
        96,
        json!({
            "xyMm":pair(number(-1e7,1e7)),
            "fixed":pair(json!({"type":"boolean"})),
            "loadN":pair(number(-1e9,1e9))
        }),
        &["xyMm"],
    );
    let elements = rows(
        1,
        512,
        json!({
            "a":index(),"b":index(),
            "areaMm2":number(1e-6,1e9),"youngsModulusMpa":number(1e-3,1e7)
        }),
        &["a", "b", "areaMm2", "youngsModulusMpa"],
    );
    Solver{
        name:"simulate_fea",
        description:"Solve planar truss finite elements with axial bars, pin joints and small deflections. Nodes use [X,Y] pairs in mm and N. Missing fixed and loadN pairs default to [false,false] and [0,0]. Returns displacements, reactions and signed bar stresses.",
        properties:json!({
            "nodes":nodes,"elements":elements,
            "maxDisplacementMm":number(0.,1e7),"allowableStressMpa":number(0.,1e7)
        }),
        required:&["nodes","elements"],
        example:json!({
            "nodes":[{"xyMm":[0,0],"fixed":[true,true]},{"xyMm":[200,0],"fixed":[false,true]},{"xyMm":[100,100],"loadN":[0,-200]}],
            "elements":[{"a":0,"b":1,"areaMm2":10,"youngsModulusMpa":70000},{"a":0,"b":2,"areaMm2":10,"youngsModulusMpa":70000},{"a":1,"b":2,"areaMm2":10,"youngsModulusMpa":70000}],
            "maxDisplacementMm":0.1,"allowableStressMpa":50
        }),
        solve
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Node {
    xy_mm: [f64; 2],
    #[serde(default)]
    fixed: [bool; 2],
    #[serde(default)]
    load_n: [f64; 2],
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Bar {
    a: usize,
    b: usize,
    area_mm2: f64,
    youngs_modulus_mpa: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Model {
    nodes: Vec<Node>,
    elements: Vec<Bar>,
    max_displacement_mm: Option<f64>,
    allowable_stress_mpa: Option<f64>,
}

fn solve(args: Value) -> Result<Value> {
    let model: Model = serde_json::from_value(args)?;
    let nodes = model.nodes;
    let n = nodes.len();
    let fixed: Vec<_> = nodes
        .iter()
        .flat_map(|p| p.fixed.map(|x| x.then_some(0.)))
        .collect();
    let loads: Vec<_> = nodes.iter().flat_map(|p| p.load_n).collect();
    let mut k = Matrix::new(2 * n);
    let mut operators = Vec::new();
    for bar in &model.elements {
        connection(n, bar.a, bar.b)?;
        let [x0, y0] = nodes[bar.a].xy_mm;
        let [x1, y1] = nodes[bar.b].xy_mm;
        let length = (x1 - x0).hypot(y1 - y0);
        if length < 1e-6 {
            return Err("element length must be at least 1e-6 mm".into());
        }
        let (c, s) = ((x1 - x0) / length, (y1 - y0) / length);
        let (a, b) = (2 * bar.a, 2 * bar.b);
        let g = [(a, -c), (a + 1, -s), (b, c), (b + 1, s)];
        k.add(bar.youngs_modulus_mpa * bar.area_mm2 / length, &g);
        operators.push((length, g));
    }
    let u = k.solve(&loads, &fixed)?;
    let mut balance: Vec<_> = loads.iter().map(|v| -v).collect();
    let mut elements = Vec::new();
    let mut max_stress = 0_f64;
    let mut largest_ratio = 0_f64;
    let mut energy = 0.;
    for (bar, (length, g)) in model.elements.iter().zip(operators) {
        let extension: f64 = g.iter().map(|&(i, c)| u[i] * c).sum();
        let strain = extension / length;
        let stress = bar.youngs_modulus_mpa * strain;
        let force = bar.area_mm2 * stress;
        for (i, c) in g {
            balance[i] += force * c;
        }
        energy += force * extension / 2.;
        max_stress = max_stress.max(stress.abs());
        let (a, b) = (2 * bar.a, 2 * bar.b);
        largest_ratio = largest_ratio.max((u[a] - u[b]).hypot(u[a + 1] - u[b + 1]) / length);
        elements.push(
            json!({"a":bar.a,"b":bar.b,"lengthMm":length,"strain":strain,
            "axialForceN":force,"stressMpa":stress}),
        );
    }
    let residual = free_residual(&balance, &fixed);
    let force_scale = loads.iter().map(|v| v.abs()).fold(1., f64::max);
    if !energy.is_finite() || !residual.is_finite() || residual > 1e-7 * force_scale {
        return Err("truss solution failed nodal force equilibrium".into());
    }
    let mut nodal = Vec::new();
    let mut max_displacement = 0_f64;
    for (i, node) in nodes.iter().enumerate() {
        let delta = [u[2 * i], u[2 * i + 1]];
        max_displacement = max_displacement.max(delta[0].hypot(delta[1]));
        let reaction = [0, 1].map(|axis| {
            if node.fixed[axis] {
                balance[2 * i + axis]
            } else {
                0.
            }
        });
        nodal.push(json!({"displacementMm":delta,"reactionN":reaction}));
    }
    let mut failures = Vec::new();
    if super::exceeds(largest_ratio, 0.01) {
        failures.push("small_displacement_assumption");
    }
    if model
        .allowable_stress_mpa
        .is_some_and(|v| super::exceeds(max_stress, v))
    {
        failures.push("stress");
    }
    if model
        .max_displacement_mm
        .is_some_and(|v| super::exceeds(max_displacement, v))
    {
        failures.push("displacement");
    }
    Ok(json!({
        "model":"linear_planar_truss","nodes":nodal,"elements":elements,
        "maxStressMpa":max_stress,"maxDisplacementMm":max_displacement,
        "maxRelativeDisplacement":largest_ratio,"strainEnergyNmm":energy,"residualN":residual,
        "pass":failures.is_empty(),"failures":failures,
        "assumptions":["Axial elasticity only, positive stress means tension.",
            "Relative node motion above 1% of bar length exceeds this small-displacement screen.",
            "No buckling, bending, connection, fatigue or yield analysis. Limits apply only when supplied."]
    }))
}
