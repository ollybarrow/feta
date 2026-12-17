use super::{calculate, near};
use serde_json::json;
use std::f64::consts::PI;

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
