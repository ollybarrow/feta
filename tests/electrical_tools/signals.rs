use super::{calculate, near};
use serde_json::json;
use std::f64::consts::{LN_2, TAU};

#[test]
fn frequency_domain_and_pwm_reach_closed_form_landmarks() {
    let f = 1000. / TAU;
    let rc = calculate(
        "rc_lowpass",
        json!({
            "resistance_ohm":1000,"capacitance_uf":1,"frequency_hz":f
        }),
    );
    near(&rc["phase_deg"], -45.);
    near(&rc["gain"], 0.5_f64.sqrt());
    let rlc = calculate(
        "series_resonance",
        json!({
            "resistance_ohm":0.5,"inductance_uh":1000,"capacitance_uf":1000
        }),
    );
    near(&rlc["quality_factor"], 2.);
    near(&rlc["lower_hz"], f * (17_f64.sqrt() - 1.) / 4.);
    let z = calculate(
        "capacitor_impedance",
        json!({
            "capacitance_uf":1000,"esr_mohm":50,"esl_nh":1000000,"frequency_hz":f
        }),
    );
    near(&z["impedance_ohm"], 0.05);
    near(&z["resonance_hz"], f);
    // Each half-cycle halves the remaining distance to its target voltage.
    let pwm = calculate(
        "pwm_filter",
        json!({
            "high_v":3,"duty_fraction":0.5,"frequency_hz":500./LN_2,"resistance_ohm":1000,"capacitance_uf":1
        }),
    );
    near(&pwm["valley_v"], 1.);
    near(&pwm["peak_v"], 2.);
    near(&pwm["ripple_pp_v"], 1.);
}

#[test]
fn signal_margins_can_be_infeasible_even_with_individually_valid_inputs() {
    let logic = calculate(
        "logic_levels",
        json!({
            "output_low_max_v":0.3,"output_high_min_v":2.5,"input_low_max_v":0.8,"input_high_min_v":3
        }),
    );
    near(&logic["high_margin_v"], -0.5);
    assert_eq!(logic["pass"], false);
    let bus = calculate(
        "i2c_pullup",
        json!({
            "supply_v":3.3,"low_max_v":0.3,"sink_ma":3,"bus_pf":500,"rise_limit_ns":100
        }),
    );
    near(&bus["minimum_ohm"], 1000.);
    near(&bus["maximum_ohm"], 236.0445002288);
    assert_eq!(bus["feasible"], false);
    let amp = calculate(
        "amplifier_swing",
        json!({
            "feedback_ohm":200,"ground_ohm":100,"input_min_v":0,"input_max_v":1,
            "swing_min_v":0.1,"swing_max_v":3.1
        }),
    );
    near(&amp["gain"], 3.);
    near(&amp["low_margin_v"], -0.1);
    assert_eq!(amp["pass"], false);
}

#[test]
fn sensor_and_converter_results_use_physical_units() {
    let t = calculate(
        "thermistor",
        json!({
            "supply_v":5,"node_v":2.5,"pullup_ohm":10000,"resistance_25c_ohm":10000,"beta_k":3950
        }),
    );
    near(&t["temperature_c"], 25.);
    near(&t["self_heating_mw"], 0.625);
    let noise = calculate(
        "resistor_noise",
        json!({
            "resistance_ohm":1000,"temperature_c":26.85,"bandwidth_hz":1000
        }),
    );
    near(&noise["rms_v"], (1.6567788e-14_f64).sqrt());
    let adc = calculate(
        "adc_quantization",
        json!({"bits":8,"reference_v":2,"input_v":2}),
    );
    assert_eq!(adc["code"], 255);
    near(&adc["error_v"], -1. / 256.);
    let settling = calculate(
        "adc_acquisition",
        json!({
            "bits":8,"source_ohm":900,"switch_ohm":100,"sample_pf":10,"acquisition_ns":80.*LN_2
        }),
    );
    near(&settling["minimum_ns"], 90. * LN_2);
    near(&settling["residual_lsb"], 1.);
    assert_eq!(settling["pass"], false);
}
