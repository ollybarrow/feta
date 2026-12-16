//! Nonlinear motion of a driven rigid arm with one revolute joint. Integrate
//! motor work and viscous dissipation alongside angle and angular speed so the
//! energy balance provides an independent numerical check at each step.
use super::{number, Result, Solver};
use serde::Deserialize;
use serde_json::{json, Value};
use std::f64::consts::TAU;

pub(super) fn solver() -> Solver {
    Solver{
        name:"simulate_dynamics",
        description:"Integrate a driven hinged arm about a fixed pivot. Use pivot inertia, centre-of-mass radius, and angle from downward vertical. Gravity defaults to 9.80665 m/s². Initial conditions, drive, damping and spring default to zero. Returns a time series including both endpoints.",
        properties:json!({
            "massKg":number(1e-9,1e6),"comRadiusMm":number(0.,1e6),"inertiaKgM2":number(1e-12,1e12),
            "gravityMS2":number(0.,1e5),"springNmRad":number(0.,1e9),"dampingNmsRad":number(0.,1e9),
            "initialAngleDeg":number(-1e6,1e6),"initialSpeedRadS":number(-1e6,1e6),
            "driveTorqueNm":number(-1e9,1e9),"sineTorqueNm":number(-1e9,1e9),"driveHz":number(0.,1e6),
            "durationS":number(1e-6,1e5),"samples":{"type":"integer","minimum":2,"maximum":1025},
            "maxAbsAngleDeg":number(0.,1e9),"maxSpeedRadS":number(0.,1e9)
        }),
        required:&["massKg","comRadiusMm","inertiaKgM2","durationS","samples"],
        example:json!({"massKg":1,"comRadiusMm":200,"inertiaKgM2":0.05,"initialAngleDeg":30,
            "dampingNmsRad":0.02,"durationS":2,"samples":21,"maxAbsAngleDeg":35}),
        solve
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Model {
    mass_kg: f64,
    com_radius_mm: f64,
    inertia_kg_m2: f64,
    duration_s: f64,
    samples: u32,
    gravity_m_s2: Option<f64>,
    #[serde(default)]
    spring_nm_rad: f64,
    #[serde(default)]
    damping_nms_rad: f64,
    #[serde(default)]
    initial_angle_deg: f64,
    #[serde(default)]
    initial_speed_rad_s: f64,
    #[serde(default)]
    drive_torque_nm: f64,
    #[serde(default)]
    sine_torque_nm: f64,
    #[serde(default)]
    drive_hz: f64,
    max_abs_angle_deg: Option<f64>,
    max_speed_rad_s: Option<f64>,
}

// [radians, radians/s, J of drive work, J lost to viscous damping]
type State = [f64; 4];

impl Model {
    fn gravity_torque(&self) -> f64 {
        self.mass_kg * self.gravity_m_s2.unwrap_or(9.80665) * self.com_radius_mm / 1000.
    }

    fn rate(&self, time: f64, [angle, speed, _, _]: State) -> State {
        let drive = self.drive_torque_nm + self.sine_torque_nm * (TAU * self.drive_hz * time).sin();
        let damper = self.damping_nms_rad * speed;
        let net = drive - damper - self.gravity_torque() * angle.sin() - self.spring_nm_rad * angle;
        [
            speed,
            net / self.inertia_kg_m2,
            drive * speed,
            damper * speed,
        ]
    }

    fn step(&self, t: f64, s: State, h: f64) -> State {
        let add = |k: State, dt: f64| std::array::from_fn(|i| s[i] + dt * k[i]);
        let a = self.rate(t, s);
        let b = self.rate(t + h / 2., add(a, h / 2.));
        let c = self.rate(t + h / 2., add(b, h / 2.));
        let d = self.rate(t + h, add(c, h));
        std::array::from_fn(|i| s[i] + h * (a[i] + 2. * (b[i] + c[i]) + d[i]) / 6.)
    }

    fn energy(&self, [angle, speed, _, _]: State) -> f64 {
        0.5 * self.inertia_kg_m2 * speed.powi(2)
            + 0.5 * self.spring_nm_rad * angle.powi(2)
            + 2. * self.gravity_torque() * (angle / 2.).sin().powi(2)
    }
}

fn solve(args: Value) -> Result<Value> {
    let m: Model = serde_json::from_value(args)?;
    if !(2..=1025).contains(&m.samples) {
        return Err("samples must be between 2 and 1025".into());
    }
    if m.inertia_kg_m2 * (1. + 1e-12) < m.mass_kg * (m.com_radius_mm / 1000.).powi(2) {
        return Err("inertiaKgM2 about the pivot cannot be below massKg times squared centre radius in metres".into());
    }
    if (m.sine_torque_nm == 0.) != (m.drive_hz == 0.) {
        return Err("use nonzero sineTorqueNm and positive driveHz together".into());
    }
    let rate = ((m.spring_nm_rad + m.gravity_torque()) / m.inertia_kg_m2)
        .sqrt()
        .max(m.damping_nms_rad / m.inertia_kg_m2)
        .max(TAU * m.drive_hz)
        .max(((m.drive_torque_nm.abs() + m.sine_torque_nm.abs()) / m.inertia_kg_m2).sqrt())
        .max(1e-12);
    let mut state = [
        m.initial_angle_deg.to_radians(),
        m.initial_speed_rad_s,
        0.,
        0.,
    ];
    let initial = m.energy(state);
    let mut worst_error = 0_f64;
    let mut energy_scale = initial;
    let mut peak_angle = m.initial_angle_deg.abs();
    let mut peak_speed = state[1].abs();
    let mut rows = Vec::new();
    let mut time = 0.;
    let mut steps = 0;
    for index in 0..m.samples {
        let target = m.duration_s * f64::from(index) / f64::from(m.samples - 1);
        while time < target {
            if steps >= 100_000 {
                return Err(
                    "dynamics needs more than 100000 steps, reduce duration or stiffness".into(),
                );
            }
            // Resolve natural, drive and damping rates. Also limit angular
            // advance when the gravitational torque is nonlinear.
            let local = if m.gravity_torque() > 0. {
                rate.max(state[1].abs())
            } else {
                rate
            };
            let h = (target - time).min(0.03 / local);
            if time + h == time {
                return Err("dynamics step below time resolution".into());
            }
            state = m.step(time, state, h);
            time += h;
            steps += 1;
            let energy = m.energy(state);
            let error = energy - initial - state[2] + state[3];
            if !error.is_finite() || state[0].abs() > 1e9 || state[1].abs() > 1e9 {
                return Err("motion exceeds numerical range".into());
            }
            peak_angle = peak_angle.max(state[0].to_degrees().abs());
            peak_speed = peak_speed.max(state[1].abs());
            worst_error = worst_error.max(error.abs());
            energy_scale = energy_scale
                .max(energy)
                .max(state[2].abs())
                .max(state[3].abs());
        }
        let [angle, speed, work, dissipation] = state;
        rows.push(
            json!({"timeS":target,"angleDeg":angle.to_degrees(),"speedRadS":speed,
            "accelerationRadS2":m.rate(target,state)[1],
            "centerMm":[m.com_radius_mm*angle.sin(),-m.com_radius_mm*angle.cos()],
            "mechanicalEnergyJ":m.energy(state),"driveWorkJ":work,"dissipatedJ":dissipation}),
        );
    }
    let mut failures = Vec::new();
    if worst_error > 1e-12 + 1e-5 * energy_scale {
        failures.push("energy_balance");
    }
    if m.max_abs_angle_deg
        .is_some_and(|v| super::exceeds(peak_angle, v))
    {
        failures.push("angle");
    }
    if m.max_speed_rad_s
        .is_some_and(|v| super::exceeds(peak_speed, v))
    {
        failures.push("speed");
    }
    Ok(json!({
        "model":"driven_revolute_arm","steps":steps,"samples":rows,"peakAbsAngleDeg":peak_angle,
        "peakSpeedRadS":peak_speed,"maxEnergyResidualJ":worst_error,
        "pass":failures.is_empty(),"failures":failures,
        "assumptions":["One rigid body in a vertical plane, fixed frictionless pivot plus specified viscous damper.",
            "Positive angle swings toward +X. Spring rest angle is zero.",
            "RK4 sampled limits and energy balance only. No hard stops, contact or multi-body constraints."]
    }))
}
