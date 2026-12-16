use super::*;

pub(super) const TOOLS: &[Spec] = &[
    circuit!(i2c_pullup,
    "Find the feasible I²C pull-up resistance interval from guaranteed sink current and 30–70% RC rise time.", {
        supply_v: VOLTS => 3.3, low_max_v: LEVEL => 0.4, sink_ma: range(0.001, 1000.) => 3,
        bus_pf: range(0.001, 1e6) => 150, rise_limit_ns: range(0.001, 1e6) => 300
    }, {
        if low_max_v >= supply_v {
            return Err("low_max_v must be below supply_v".into());
        }
        let min = 1000. * (supply_v-low_max_v) / sink_ma;
        let max = 1000. * rise_limit_ns / ((7_f64/3.).ln() * bus_pf);
        Ok(json!({"minimum_ohm":min,"maximum_ohm":max,"feasible":min<=max}))
    }),
    circuit!(adc_quantization,
    "Quantize a unipolar signal with an ideal floor-code ADC, saturating at the endpoints and reporting bin-center error.", {
        bits: BITS => 12, reference_v: VOLTS => 3.3, input_v: range(-60., 60.) => 1.25
    }, {
        let levels = 2_f64.powi(bits as i32);
        let lsb = reference_v / levels;
        let code = (input_v / lsb).floor().clamp(0., levels-1.);
        let center = (code+0.5)*lsb;
        Ok(json!({"code":code as u64,"lsb_v":lsb,"bin_center_v":center,
            "error_v":center-input_v,"within_range":(0. ..=reference_v).contains(&input_v)}))
    }),
    circuit!(adc_acquisition,
    "Check whether a sample capacitor settles to half an ADC LSB after a full-scale step through source and switch resistance.", {
        bits: BITS => 12, source_ohm: OHMS => 10000, switch_ohm: range(0., 1e9) => 500,
        sample_pf: range(0.001, 1e6) => 10, acquisition_ns: range(0.001, 1e9) => 1000
    }, {
        let tau_ns = (source_ohm+switch_ohm) * sample_pf * 0.001;
        let required = (bits+1.) * std::f64::consts::LN_2 * tau_ns;
        Ok(json!({"minimum_ns":required,"margin_ns":acquisition_ns-required,
            "residual_lsb":(-acquisition_ns/tau_ns).exp()*2_f64.powi(bits as i32),
            "pass":acquisition_ns >= required}))
    }),
    circuit!(amplifier_swing,
    "Check a ground-referenced non-inverting amplifier over an input interval against specified output swing limits.", {
        feedback_ohm: OHMS => 10000, ground_ohm: OHMS => 2000, input_min_v: LEVEL => 0.1,
        input_max_v: VOLTS => 0.5, swing_min_v: LEVEL => 0.05, swing_max_v: VOLTS => 3.2
    }, {
        if input_min_v > input_max_v || swing_min_v >= swing_max_v {
            return Err("input and swing intervals must be ordered with positive swing span".into());
        }
        let gain = 1. + feedback_ohm/ground_ohm;
        let low = gain*input_min_v;
        let high = gain*input_max_v;
        Ok(json!({"gain":gain,"required_min_v":low,"required_max_v":high,
            "low_margin_v":low-swing_min_v,"high_margin_v":swing_max_v-high,
            "pass":low >= swing_min_v && high <= swing_max_v}))
    }),
    circuit!(thermistor,
    "Convert a divider voltage to NTC temperature with the beta model and estimate sensor self-heating power.", {
        supply_v: VOLTS => 3.3, node_v: VOLTS => 1.65, pullup_ohm: OHMS => 10000,
        resistance_25c_ohm: OHMS => 10000, beta_k: range(100., 100000.) => 3950
    }, {
        if node_v >= supply_v {
            return Err("node_v must be below supply_v with the NTC to ground".into());
        }
        let r = pullup_ohm * node_v / (supply_v-node_v);
        let inverse_k = 1./298.15 + (r/resistance_25c_ohm).ln()/beta_k;
        if inverse_k <= 0. {
            return Err("voltage and resistance imply a nonphysical beta-model temperature".into());
        }
        Ok(json!({"resistance_ohm":r,"temperature_c":inverse_k.recip()-273.15,
            "self_heating_mw":1000.*node_v.powi(2)/r}))
    }),
    circuit!(pwm_filter,
    "Predict steady-state peak-to-peak ripple and DC level of a zero-to-high PWM waveform through an unloaded RC filter.", {
        high_v: VOLTS => 3.3, duty_fraction: FRACTION => 0.4, frequency_hz: HZ => 20000,
        resistance_ohm: OHMS => 10000, capacitance_uf: UF => 1
    }, {
        let period_in_tau = 1e6 / (frequency_hz * resistance_ohm * capacitance_uf);
        // exp_m1 preserves the voltage delta for long filter time constants.
        let on = duty_fraction*period_in_tau;
        let off = (1.-duty_fraction)*period_in_tau;
        let peak = high_v * (-on).exp_m1() / (-period_in_tau).exp_m1();
        Ok(json!({"mean_v":high_v*duty_fraction,"peak_v":peak,"valley_v":peak*(-off).exp(),
            "ripple_pp_v":peak * -(-off).exp_m1()}))
    }),
    circuit!(resistor_noise,
    "Estimate open-circuit Johnson noise density and RMS voltage over an equivalent noise bandwidth.", {
        resistance_ohm: OHMS => 10000, temperature_c: TEMP_C => 25, bandwidth_hz: HZ => 20000
    }, {
        let density = (4. * 1.380649e-23 * (temperature_c+273.15) * resistance_ohm).sqrt();
        Ok(json!({"density_nv_per_sqrt_hz":density*1e9,"rms_v":density*bandwidth_hz.sqrt()}))
    }),
    circuit!(logic_levels,
    "Check worst-case low and high DC noise margins from guaranteed driver outputs and receiver thresholds.", {
        output_low_max_v: LEVEL => 0.4, output_high_min_v: VOLTS => 2.4,
        input_low_max_v: LEVEL => 0.8, input_high_min_v: VOLTS => 2
    }, {
        if output_low_max_v >= output_high_min_v || input_low_max_v >= input_high_min_v {
            return Err("each low limit must be below the corresponding high limit".into());
        }
        let low = input_low_max_v-output_low_max_v;
        let high = output_high_min_v-input_high_min_v;
        Ok(json!({"low_margin_v":low,"high_margin_v":high,"pass":low >= 0. && high >= 0.}))
    }),
];
