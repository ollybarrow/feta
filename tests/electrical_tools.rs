use feta::{operations::run, session::Session};
use serde_json::{json, Value};
use std::f64::consts::{LN_2, PI, TAU};

fn calculate(name: &str, args: Value) -> Value {
    run(&mut Session::default(), &format!("electrical_{name}"), args).unwrap()
}

fn near(value: &Value, expected: f64) {
    let actual = value.as_f64().unwrap();
    assert!(
        (actual - expected).abs() <= 1e-9 * expected.abs().max(1e-10),
        "{actual} differs from {expected}"
    );
}

#[test]
fn dc_networks_check_loading_balancing_and_limits() {
    let r = calculate(
        "parallel_resistors",
        json!({"supply_v":10,"branches_ohm":[100,400]}),
    );
    near(&r["equivalent_ohm"], 80.);
    near(&r["power_w"], 1.25);
    near(&r["branches"][1]["current_a"], 0.025);
    let d = calculate(
        "loaded_divider",
        json!({
            "supply_v":12,"top_ohm":100,"bottom_ohm":100,"load_ohm":50
        }),
    );
    near(&d["source_ohm"], 50.);
    near(&d["loaded_v"], 3.);
    let b = calculate(
        "wheatstone_bridge",
        json!({
            "excitation_v":8,"left_top_ohm":200,"left_bottom_ohm":600,
            "right_top_ohm":100,"right_bottom_ohm":300
        }),
    );
    near(&b["common_mode_v"], 6.);
    near(&b["differential_mv"], 0.);
    let led = calculate(
        "led_resistor",
        json!({
            "supply_max_v":5,"forward_min_v":2,"current_limit_ma":10,"tolerance_fraction":0.05
        }),
    );
    near(&led["e24_ohm"], 330.);
    near(&led["max_current_ma"], 3000. / 313.5);
    let shunt = calculate(
        "current_shunt",
        json!({
            "current_a":4,"shunt_mohm":50,"gain":10,"full_scale_v":3.3,"power_limit_w":0.5
        }),
    );
    near(&shunt["output_v"], 2.);
    near(&shunt["power_w"], 0.8);
    assert_eq!(shunt["pass"], false);
}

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

#[test]
fn power_rails_and_thermal_budgets_account_for_losses() {
    let rail = calculate(
        "rail_budget",
        json!({
            "supply_v":5,"rating_a":2,"loads_a":[1,0.5],"reserve_fraction":0.25
        }),
    );
    near(&rail["minimum_rating_a"], 2.);
    near(&rail["load_w"], 7.5);
    assert_eq!(rail["pass"], true);
    let batt = calculate(
        "battery_runtime",
        json!({
            "capacity_wh":20,"usable_fraction":0.8,"active_w":4,"sleep_w":0,
            "active_fraction":0.25,"efficiency":0.8,"idle_mw":750
        }),
    );
    near(&batt["runtime_hours"], 8.);
    let reg = calculate(
        "ldo_thermal",
        json!({
            "input_v":5,"output_v":3,"current_a":0.5,"ground_ma":20,"dropout_v":1,
            "ambient_c":25,"junction_limit_c":125,"theta_ja_k_per_w":100
        }),
    );
    near(&reg["junction_c"], 135.);
    assert_eq!(reg["pass"], false);
    let thermal = calculate(
        "heatsink",
        json!({
            "loss_w":10,"ambient_c":25,"junction_limit_c":125,"theta_jc_k_per_w":2,
            "pad_mm":0.5,"area_mm2":100,"conductivity_w_per_mk":5
        }),
    );
    near(&thermal["max_sink_k_per_w"], 7.);
}

#[test]
fn energy_storage_checks_flag_unreachable_targets() {
    let hold = calculate(
        "hold_up",
        json!({
            "start_v":5,"minimum_v":4,"current_a":2,"esr_mohm":500,"hold_ms":10,"effective_uf":5000
        }),
    );
    assert_eq!(hold["pass"], false);
    assert_eq!(hold["minimum_uf"], Value::Null);
    let inrush = calculate(
        "capacitor_inrush",
        json!({
            "supply_v":10,"series_ohm":10,"capacitance_uf":100,"current_limit_a":2,"target_fraction":0.5
        }),
    );
    near(&inrush["charge_ms"], LN_2);
    near(&inrush["total_resistive_loss_j"], 0.005);
    let coil = calculate(
        "coil_step",
        json!({
            "supply_v":10,"winding_ohm":10,"inductance_uh":10000,"pickup_a":0.5
        }),
    );
    near(&coil["pickup_ms"], LN_2);
    let mut buck =
        json!({"input_v":10,"output_v":5,"load_a":2,"frequency_hz":100000,"inductance_uh":25});
    near(
        &calculate("buck_ripple", buck.clone())["ccm"]["peak_a"],
        2.5,
    );
    buck["load_a"] = json!(0.25);
    assert_eq!(calculate("buck_ripple", buck)["ccm"], Value::Null);
}

#[test]
fn board_checks_use_finished_dimensions_and_stackup() {
    let trace = calculate(
        "pcb_trace",
        json!({
            "length_mm":100,"width_mm":2,"copper_um":50,"current_a":2,"temperature_c":20,"max_drop_mv":50
        }),
    );
    near(&trace["drop_mv"], 34.482);
    let via = calculate(
        "via_barrel",
        json!({
            "finished_hole_mm":0.2,"plating_um":50,"pad_mm":0.6,"offset_mm":0.1,
            "min_ring_mm":0.08,"board_mm":1,"parallel_count":2,"temperature_c":20
        }),
    );
    near(&via["parallel_ohm"], 0.017241e-3 / (PI * 0.025));
    near(&via["worst_ring_mm"], 0.05);
    assert_eq!(via["pass"], false);
    let line = calculate(
        "microstrip",
        json!({
            "width_mm":0.3,"dielectric_height_mm":0.16,"relative_permittivity":4.1,"length_mm":100
        }),
    );
    near(&line["impedance_ohm"], 52.24284794);
    let skew = calculate(
        "length_matching",
        json!({
            "lengths_mm":[100,95,99],"delay_ps_per_mm":6,"skew_limit_ps":12
        }),
    );
    near(&skew["skew_ps"], 30.);
    near(&skew["minimum_extra_mm"][1], 3.);
}

#[test]
fn harness_checks_count_both_polarities_and_purchase_spare() {
    let wire = calculate(
        "wire_drop",
        json!({
            "awg":36,"one_way_mm":500,"current_a":0.1,"temperature_c":20,"max_drop_mv":140
        }),
    );
    near(&wire["loop_ohm"], 0.017241 / (PI * 0.127_f64.powi(2) / 4.));
    assert_eq!(wire["thinnest_awg"], 36);
    let bundle = calculate(
        "bundle_fill",
        json!({
            "outside_diameters_mm":[3,4],"sleeve_id_mm":10,"max_fill_fraction":0.25
        }),
    );
    near(&bundle["fill_fraction"], 0.25);
    let pins = calculate(
        "connector_contacts",
        json!({
            "load_a":3,"rated_a_per_contact":2,"derating_factor":0.5,"contacts_per_polarity":2,"contact_mohm":10
        }),
    );
    near(&pins["loop_drop_mv"], 30.);
    assert_eq!(pins["minimum_contacts_per_polarity"], 3);
    assert_eq!(pins["pass"], false);
    let stock = calculate(
        "harness_stock",
        json!({
            "cut_lengths_mm":[300,700],"awg":36,"assemblies":10,"spare_fraction":0.1,"cost_per_m":2
        }),
    );
    near(&stock["purchase_cost"], 22.);
    near(
        &stock["net_copper_g"],
        10. * 8.96 * PI * 0.127_f64.powi(2) / 4.,
    );
}

#[test]
fn invalid_inputs_include_nested_and_cross_field_errors() {
    let mut session = Session::default();
    for (name, args) in [
        (
            "parallel_resistors",
            json!({"supply_v":5,"branches_ohm":[1,0]}),
        ),
        (
            "parallel_resistors",
            json!({"supply_v":5,"branches_ohm":[1,"2"]}),
        ),
        (
            "parallel_resistors",
            json!({"supply_v":5,"branches_ohm":vec![1;129]}),
        ),
        (
            "length_matching",
            json!({"lengths_mm":[5],"delay_ps_per_mm":5,"skew_limit_ps":10}),
        ),
        (
            "adc_quantization",
            json!({"bits":2.5,"reference_v":5,"input_v":0}),
        ),
        (
            "adc_quantization",
            json!({"bits":33,"reference_v":5,"input_v":0}),
        ),
        (
            "buck_ripple",
            json!({"input_v":5,"output_v":5,"load_a":1,"frequency_hz":5,"inductance_uh":5}),
        ),
        (
            "microstrip",
            json!({"width_mm":0.001,"dielectric_height_mm":1,"relative_permittivity":4,"length_mm":1}),
        ),
        (
            "led_resistor",
            json!({"supply_max_v":5,"forward_min_v":5,"current_limit_ma":20,"tolerance_fraction":0.05}),
        ),
        (
            "resistor_noise",
            json!({"resistance_ohm":1000,"temperature_c":-274,"bandwidth_hz":1000}),
        ),
    ] {
        let error = run(&mut session, &format!("electrical_{name}"), args).unwrap_err();
        assert_eq!(error.code, "invalid_request");
    }
    assert_eq!(session.revision, 0);
}
