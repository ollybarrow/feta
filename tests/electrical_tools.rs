#[path = "electrical_tools/fabrication.rs"]
mod fabrication;
#[path = "electrical_tools/power.rs"]
mod power;
#[path = "electrical_tools/signals.rs"]
mod signals;

use feta::{operations::run, session::Session};
use serde_json::{json, Value};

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
