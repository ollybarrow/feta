//! Nonlinear nodal pressure solve. A pipe maps its signed pressure drop to
//! signed flow and slope. The slopes form the Newton conductance matrix.
use super::{
    index,
    linear::{connection, free_residual, Matrix},
    number, rows, Result, Solver,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::f64::consts::FRAC_PI_4;

pub(super) fn solver() -> Solver {
    let nodes = rows(
        2,
        64,
        json!({
            "pressurePa":number(-1e9,1e9),"sourceMlS":number(-1e9,1e9)
        }),
        &[],
    );
    let pipes = rows(
        1,
        128,
        json!({
            "a":index(),"b":index(),"lengthMm":number(0.1,1e8),"diameterMm":number(0.01,5000.),
            "roughnessMm":number(0.,250.),"lossFactor":number(0.,1e6)
        }),
        &["a", "b", "lengthMm", "diameterMm"],
    );
    Solver {
        name:"simulate_fluid",
        description:"Solve steady incompressible round-pipe networks with Darcy-Weisbach loss. Fix pressurePa at a reservoir per connected group. Positive sourceMlS injects fluid, negative withdraws. Sources, wall roughness and minor loss factors default to zero.",
        properties:json!({"nodes":nodes,"pipes":pipes,"densityKgM3":number(1e-3,1e5),
            "viscosityPaS":number(1e-7,1e4),"maxVelocityMS":number(0.,1e5)}),
        required:&["nodes","pipes","densityKgM3","viscosityPaS"],
        example:json!({
            "nodes":[{"pressurePa":0},{"sourceMlS":2},{}],
            "pipes":[{"a":1,"b":2,"lengthMm":500,"diameterMm":4},
                {"a":2,"b":0,"lengthMm":500,"diameterMm":4}],
            "densityKgM3":1000,"viscosityPaS":0.001,"maxVelocityMS":1
        }),
        solve
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Node {
    pressure_pa: Option<f64>,
    #[serde(default)]
    source_ml_s: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Pipe {
    a: usize,
    b: usize,
    length_mm: f64,
    diameter_mm: f64,
    #[serde(default)]
    roughness_mm: f64,
    #[serde(default)]
    loss_factor: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Model {
    nodes: Vec<Node>,
    pipes: Vec<Pipe>,
    density_kg_m3: f64,
    viscosity_pa_s: f64,
    max_velocity_m_s: Option<f64>,
}

struct Flow {
    velocity: f64,
    ml_s: f64,
    reynolds: f64,
    slope: f64,
}

impl Pipe {
    fn flow(&self, delta: f64, model: &Model) -> Flow {
        let d = self.diameter_mm / 1000.;
        let length_ratio = self.length_mm / self.diameter_mm;
        let rel_roughness = self.roughness_mm / self.diameter_mm;
        let rho = model.density_kg_m3;
        let mu = model.viscosity_pa_s;
        let re_scale = rho * d / mu;
        let linear = 32. * mu * length_ratio / d;
        let loss = |v: f64| {
            let re = re_scale * v;
            let laminar = linear * v;
            let major = if re <= 2300. {
                laminar
            } else {
                // Haaland turbulent friction, blended only across transition.
                let inverse = -1.8 * ((rel_roughness / 3.7).powf(1.11) + 6.9 / re).log10();
                let turbulent = 0.5 * rho * length_ratio * (v / inverse).powi(2);
                let t = ((re - 2300.) / 1700.).min(1.);
                laminar + (t * t * (3. - 2. * t)) * (turbulent - laminar)
            };
            major + 0.5 * rho * self.loss_factor * v * v
        };
        let p = delta.abs();
        let laminar_speed = p / linear;
        let (speed, derivative) =
            if p == 0. || (re_scale * laminar_speed <= 2300. && self.loss_factor == 0.) {
                (laminar_speed, linear)
            } else {
                let mut lo = 0.;
                let mut hi = laminar_speed.min(1.);
                // Under the input bounds the linear upper bound is reached in
                // fewer than 72 doublings, even for a very short wide pipe.
                for _ in 0..72 {
                    if loss(hi) >= p || hi >= laminar_speed {
                        break;
                    }
                    hi = (hi * 2.).min(laminar_speed);
                }
                for _ in 0..60 {
                    let mid = (lo + hi) / 2.;
                    if loss(mid) < p {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
                let v = (lo + hi) / 2.;
                let h = v * 1e-5;
                (v, (loss(v + h) - loss(v - h)) / (2. * h))
            };
        let velocity = speed * delta.signum();
        let scale = FRAC_PI_4 * self.diameter_mm.powi(2); // mm² × m/s = mL/s
        Flow {
            velocity,
            ml_s: velocity * scale,
            reynolds: speed * re_scale,
            slope: scale / derivative,
        }
    }
}

struct State {
    flows: Vec<Flow>,
    imbalance: Vec<f64>,
    error: f64,
}

impl Model {
    fn evaluate(&self, p: &[f64]) -> State {
        let mut imbalance: Vec<_> = self.nodes.iter().map(|n| n.source_ml_s).collect();
        let mut flows = Vec::new();
        for pipe in &self.pipes {
            let flow = pipe.flow(p[pipe.a] - p[pipe.b], self);
            imbalance[pipe.a] -= flow.ml_s;
            imbalance[pipe.b] += flow.ml_s;
            flows.push(flow);
        }
        let error = self
            .nodes
            .iter()
            .zip(&imbalance)
            .filter(|(n, _)| n.pressure_pa.is_none())
            .map(|(_, x)| x * x)
            .sum();
        State {
            flows,
            imbalance,
            error,
        }
    }
}

fn solve(args: Value) -> Result<Value> {
    let model: Model = serde_json::from_value(args)?;
    let n = model.nodes.len();
    for pipe in &model.pipes {
        connection(n, pipe.a, pipe.b)?;
        if pipe.roughness_mm > 0.05 * pipe.diameter_mm {
            return Err("pipe roughness must not exceed 5% of its diameter".into());
        }
    }
    let reference = model
        .nodes
        .iter()
        .find_map(|v| v.pressure_pa)
        .ok_or("supply at least one node with pressurePa")?;
    let mut p: Vec<_> = model
        .nodes
        .iter()
        .map(|v| v.pressure_pa.unwrap_or(reference) - reference)
        .collect();
    let fixed: Vec<_> = model
        .nodes
        .iter()
        .map(|v| v.pressure_pa.map(|_| 0.))
        .collect();
    let mut state = model.evaluate(&p);
    let mut iterations = 0;
    let residual = loop {
        let mut k = Matrix::new(n);
        let mut scale: Vec<_> = model
            .nodes
            .iter()
            .map(|node| node.source_ml_s.abs())
            .collect();
        for (pipe, flow) in model.pipes.iter().zip(&state.flows) {
            if !flow.slope.is_finite() || flow.slope <= 0. || !flow.ml_s.is_finite() {
                return Err("hydraulic model is outside numerical range".into());
            }
            scale[pipe.a] += flow.ml_s.abs();
            scale[pipe.b] += flow.ml_s.abs();
            k.add(flow.slope, &[(pipe.a, 1.), (pipe.b, -1.)]);
        }
        // Solve even at zero residual to reject disconnected floating loops.
        let delta = k.solve(&state.imbalance, &fixed)?;
        if (0..n).all(|i| fixed[i].is_some() || state.imbalance[i].abs() <= 1e-10 + 1e-9 * scale[i])
        {
            break free_residual(&state.imbalance, &fixed);
        }
        if iterations >= 40 {
            return Err("pipe network did not converge within 40 iterations".into());
        }
        let mut factor = 1.;
        let (next, trial) = (0..16)
            .find_map(|_| {
                let trial: Vec<_> = p.iter().zip(&delta).map(|(x, y)| x + factor * y).collect();
                let next = model.evaluate(&trial);
                factor *= 0.5;
                (next.error < state.error).then_some((next, trial))
            })
            .ok_or("pipe network failed to reduce mass imbalance, check boundary data")?;
        state = next;
        p = trial;
        iterations += 1;
    };
    let mut nodes = Vec::new();
    for (i, node) in model.nodes.iter().enumerate() {
        let pressure = node.pressure_pa.unwrap_or(reference + p[i]);
        let supply = if node.pressure_pa.is_some() {
            -state.imbalance[i]
        } else {
            0.
        };
        nodes.push(json!({"pressurePa":pressure,"boundarySupplyMlS":supply}));
    }
    let mut pipes = Vec::new();
    let mut max_speed = 0_f64;
    let mut power = 0.;
    let mut failures = Vec::new();
    for (pipe, flow) in model.pipes.iter().zip(state.flows) {
        let dp = p[pipe.a] - p[pipe.b];
        max_speed = max_speed.max(flow.velocity.abs());
        power += dp * flow.ml_s * 1e-6;
        let regime = match flow.reynolds {
            r if r <= 2300. => "laminar",
            r if r < 4000. => "transition",
            _ => "turbulent",
        };
        if regime == "transition" && !failures.contains(&"transition") {
            failures.push("transition");
        }
        if flow.reynolds > 1e8 && !failures.contains(&"reynolds_range") {
            failures.push("reynolds_range");
        }
        pipes.push(
            json!({"a":pipe.a,"b":pipe.b,"flowMlS":flow.ml_s,"velocityMS":flow.velocity,
            "pressureDropPa":dp,"reynolds":flow.reynolds,"regime":regime}),
        );
    }
    if model
        .max_velocity_m_s
        .is_some_and(|limit| super::exceeds(max_speed, limit))
    {
        failures.push("velocity");
    }
    if !power.is_finite() {
        return Err("hydraulic loss outside numerical range".into());
    }
    Ok(json!({
        "model":"steady_pipe_network","nodes":nodes,"pipes":pipes,"iterations":iterations,
        "residualMlS":residual,"maxVelocityMS":max_speed,"dissipationW":power,
        "pass":failures.is_empty(),"failures":failures,
        "assumptions":["Incompressible Newtonian fluid, fully developed flow at equal elevation. No cavitation check.",
            "Pressure is gauge pressure. Positive flow runs from a to b.",
            "Laminar Hagen-Poiseuille and turbulent Haaland. Interpolated Reynolds 2300–4000 and values above 1e8 fail the validity screen."]
    }))
}
