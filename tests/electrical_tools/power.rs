use super::{calculate, near};
use serde_json::{json, Value};
use std::f64::consts::LN_2;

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
