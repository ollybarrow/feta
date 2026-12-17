use super::{Model, Pipe};
use std::f64::consts::FRAC_PI_4;

pub(super) struct Flow {
    pub(super) velocity: f64,
    pub(super) ml_s: f64,
    pub(super) reynolds: f64,
    pub(super) slope: f64,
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

pub(super) struct State {
    pub(super) flows: Vec<Flow>,
    pub(super) imbalance: Vec<f64>,
    pub(super) error: f64,
}

impl Model {
    pub(super) fn evaluate(&self, p: &[f64]) -> State {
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
