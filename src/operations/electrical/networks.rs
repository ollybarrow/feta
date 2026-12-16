use super::*;

pub(super) const TOOLS: &[Spec] = &[
    circuit!(parallel_resistors,
    "Find equivalent resistance, branch currents and dissipation for parallel loads on a DC rail.", {
        supply_v: VOLTS => 5, branches_ohm: List(OHMS, 1) => [1000, 2000, 2000]
    }, {
        let conductance: f64 = branches_ohm.iter().map(|r| r.recip()).sum();
        let branches: Vec<_> = branches_ohm.iter().map(|r| {
            let amps = supply_v / r;
            json!({"current_a":amps, "power_w":amps * supply_v})
        }).collect();
        Ok(json!({"equivalent_ohm":conductance.recip(), "current_a":supply_v * conductance,
            "power_w":supply_v.powi(2) * conductance, "branches":branches}))
    }),
    circuit!(loaded_divider,
    "Evaluate divider loading, Thévenin source resistance and output droop with a resistive load to ground.", {
        supply_v: VOLTS => 5, top_ohm: OHMS => 10000, bottom_ohm: OHMS => 10000, load_ohm: OHMS => 47000
    }, {
        let open = supply_v * bottom_ohm / (top_ohm + bottom_ohm);
        let source = top_ohm * bottom_ohm / (top_ohm + bottom_ohm);
        let loaded = open * load_ohm / (source + load_ohm);
        Ok(json!({"open_v":open,"source_ohm":source,"loaded_v":loaded,
            "load_current_a":loaded/load_ohm,"droop_fraction":source/(source + load_ohm)}))
    }),
    circuit!(led_resistor,
    "Select an E24 series resistor to limit LED current at worst-case high supply and low forward voltage.", {
        supply_max_v: VOLTS => 5.25, forward_min_v: VOLTS => 1.8,
        current_limit_ma: range(0.001, 1000.) => 10, tolerance_fraction: range(0., 0.5) => 0.05
    }, {
        let drop = supply_max_v - forward_min_v;
        if drop <= 0. {
            return Err("supply_max_v must exceed forward_min_v".into());
        }
        let minimum = drop * 1000. / (current_limit_ma * (1. - tolerance_fraction));
        let nominal = e24_ceiling(minimum);
        let worst_a = drop / (nominal * (1. - tolerance_fraction));
        Ok(json!({"minimum_nominal_ohm":minimum,"e24_ohm":nominal,
            "max_current_ma":1000. * worst_a,"max_resistor_w":worst_a * drop}))
    }),
    circuit!(current_shunt,
    "Check a current-sense shunt against amplifier full scale and shunt power limits at maximum DC load.", {
        current_a: AMPS => 2, shunt_mohm: range(0.001, 10000.) => 50,
        gain: range(1., 1e6) => 20, full_scale_v: VOLTS => 3.3, power_limit_w: range(1e-6, 1000.) => 0.25
    }, {
        let resistance = shunt_mohm * 0.001;
        let drop = current_a * resistance;
        let power = drop * current_a;
        let output = drop * gain;
        Ok(json!({"drop_v":drop,"power_w":power,"output_v":output,
            "full_scale_a":full_scale_v/(gain*resistance),"power_limited_a":(power_limit_w/resistance).sqrt(),
            "pass":output <= full_scale_v && power <= power_limit_w}))
    }),
    circuit!(wheatstone_bridge,
    "Calculate unloaded Wheatstone bridge differential (left minus right), common mode and balance resistance.", {
        excitation_v: VOLTS => 3.3, left_top_ohm: OHMS => 1000, left_bottom_ohm: OHMS => 1010,
        right_top_ohm: OHMS => 1000, right_bottom_ohm: OHMS => 1000
    }, {
        let left = excitation_v * left_bottom_ohm / (left_top_ohm + left_bottom_ohm);
        let right = excitation_v * right_bottom_ohm / (right_top_ohm + right_bottom_ohm);
        Ok(json!({"left_v":left,"right_v":right,"differential_mv":1000. * (left-right),
            "common_mode_v":(left+right)/2.,"balanced_right_bottom_ohm":right_top_ohm*left_bottom_ohm/left_top_ohm}))
    }),
    circuit!(rc_lowpass,
    "Calculate the cutoff, gain and phase of an unloaded first-order RC low-pass at a chosen frequency.", {
        resistance_ohm: OHMS => 1000, capacitance_uf: UF => 0.1, frequency_hz: HZ => 1000
    }, {
        let tau = resistance_ohm * capacitance_uf * 1e-6;
        let ratio = TAU * frequency_hz * tau;
        let gain = ratio.hypot(1.).recip();
        Ok(json!({"time_constant_s":tau,"cutoff_hz":1./(TAU*tau),"gain":gain,
            "gain_db":20.*gain.log10(),"phase_deg":-ratio.atan().to_degrees()}))
    }),
    circuit!(series_resonance,
    "Find series RLC resonance, Q and half-power band edges using total series loss.", {
        resistance_ohm: OHMS => 10, inductance_uh: UH => 100, capacitance_uf: UF => 1
    }, {
        let henry = inductance_uh * 1e-6;
        let center = 1. / (TAU * (henry * capacitance_uf * 1e-6).sqrt());
        let bandwidth = resistance_ohm / (TAU * henry);
        let upper = center.hypot(bandwidth/2.) + bandwidth/2.;
        Ok(json!({"resonance_hz":center,"quality_factor":center/bandwidth,"bandwidth_hz":bandwidth,
            "lower_hz":center.powi(2)/upper,"upper_hz":upper}))
    }),
    circuit!(capacitor_impedance,
    "Estimate capacitor impedance and self-resonance from a lumped series ESR and ESL model.", {
        capacitance_uf: UF => 10, esr_mohm: range(0., 1e6) => 12,
        esl_nh: range(0.001, 1e6) => 2, frequency_hz: HZ => 1000000
    }, {
        let omega = TAU * frequency_hz;
        let henry = esl_nh * 1e-9;
        let farad = capacitance_uf * 1e-6;
        let real = esr_mohm * 0.001;
        let imaginary = omega * henry - 1. / (omega * farad);
        Ok(json!({"reactance_ohm":imaginary,"impedance_ohm":real.hypot(imaginary),
            "resonance_hz":1./(TAU*(henry*farad).sqrt())}))
    }),
];

fn e24_ceiling(minimum: f64) -> f64 {
    const E24: [u8; 24] = [
        10, 11, 12, 13, 15, 16, 18, 20, 22, 24, 27, 30, 33, 36, 39, 43, 47, 51, 56, 62, 68, 75, 82,
        91,
    ];
    let decade = 10f64.powi(minimum.log10().floor() as i32 - 1);
    E24.into_iter()
        .map(|n| f64::from(n) * decade)
        .find(|r| *r >= minimum)
        .unwrap_or(100. * decade)
}
