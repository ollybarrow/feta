use super::*;

// Annealed copper, ohm mm²/m at 20 °C with a linear temperature correction.
fn copper(temp_c: f64) -> f64 {
    0.017241 * (1. + 0.00393 * (temp_c - 20.))
}

fn awg_area(gauge: f64) -> f64 {
    let diameter_mm = 0.127 * 92_f64.powf((36. - gauge) / 39.);
    PI * diameter_mm.powi(2) / 4.
}

const AWG: Range = count(0, 40);
const LENGTH_MM: Range = range(0.001, 1e6);
const C_M_PER_S: f64 = 299_792_458.;

pub(super) const TOOLS: &[Spec] = &[
    circuit!(pcb_trace,
    "Estimate DC copper trace losses and minimum width for a voltage drop limit on one rectangular trace. Excludes thermal rise.", {
        length_mm: LENGTH_MM => 80, width_mm: range(0.001, 1000.) => 0.5, copper_um: range(0.1, 1000.) => 35,
        current_a: AMPS => 1, temperature_c: TEMP_C => 60, max_drop_mv: range(0.001, 60000.) => 100
    }, {
        let area = width_mm * copper_um * 0.001;
        let r = copper(temperature_c) * length_mm * 0.001 / area;
        let drop = 1000. * current_a * r;
        Ok(json!({"resistance_ohm":r,"drop_mv":drop,"loss_w":current_a.powi(2)*r,
            "current_density_a_mm2":current_a/area,"minimum_width_mm":width_mm*drop/max_drop_mv,
            "pass":drop <= max_drop_mv}))
    }),
    circuit!(via_barrel,
    "Estimate parallel plated via resistance and check minimum annular ring at worst drill registration offset.", {
        finished_hole_mm: range(0.01, 100.) => 0.3, plating_um: range(0.1, 1000.) => 25, pad_mm: range(0.01, 200.) => 0.7,
        offset_mm: range(0., 10.) => 0.05, min_ring_mm: range(0., 10.) => 0.1,
        board_mm: range(0.01, 100.) => 1.6, parallel_count: count(1, 10000) => 2, temperature_c: TEMP_C => 20
    }, {
        let wall = plating_um * 0.001;
        let drill = finished_hole_mm + 2.*wall;
        let area = PI * wall * (finished_hole_mm + wall);
        let single = copper(temperature_c) * board_mm * 0.001 / area;
        let ring = (pad_mm-drill)/2. - offset_mm;
        Ok(json!({"drill_mm":drill,"barrel_area_mm2":area,"single_ohm":single,"parallel_ohm":single/parallel_count,
            "worst_ring_mm":ring,"pass":ring>=min_ring_mm,
            "assumption":"Uniform plating with equal paths. Ring referenced to pre-plating drill."}))
    }),
    circuit!(microstrip,
    "Estimate quasi-static microstrip impedance and propagation delay with the zero-thickness Hammerstad–Jensen model.", {
        width_mm: range(0.001, 100.) => 0.3, dielectric_height_mm: range(0.001, 100.) => 0.16,
        relative_permittivity: range(1., 20.) => 4.1, length_mm: LENGTH_MM => 100
    }, {
        let u = width_mm/dielectric_height_mm;
        if !(0.01..=100.).contains(&u) {
            return Err("microstrip width/height must be in 0.01..=100".into());
        }
        let er = relative_permittivity;
        let a = 1. + ((u.powi(4)+(u/52.).powi(2))/(u.powi(4)+0.432)).ln()/49.
            + (u/18.1).powi(3).ln_1p()/18.7;
        let b = 0.564 * ((er-0.9)/(er+3.)).powf(0.053);
        let effective = (er+1.)/2. + (er-1.)/2. * (1.+10./u).powf(-a*b);
        let f = 6. + (TAU-6.) * (-(30.666/u).powf(0.7528)).exp();
        let z = 376.730313668 / TAU * (f/u + (2./u).hypot(1.)).ln() / effective.sqrt();
        let delay = 1e9 * effective.sqrt() / C_M_PER_S;
        Ok(json!({"effective_permittivity":effective,"impedance_ohm":z,
            "delay_ps_per_mm":delay,"delay_ps":delay*length_mm}))
    }),
    circuit!(length_matching,
    "Measure bus skew and compute per-trace length additions to reach the specified delay tolerance on a common stackup.", {
        lengths_mm: List(LENGTH_MM, 2) => [98, 99, 100], delay_ps_per_mm: range(0.001, 1e5) => 6,
        skew_limit_ps: range(0., 1e9) => 5
    }, {
        let longest = lengths_mm.iter().copied().fold(0.,f64::max);
        let shortest = lengths_mm.iter().copied().fold(longest,f64::min);
        let allowed = skew_limit_ps/delay_ps_per_mm;
        let additions: Vec<_> = lengths_mm.iter().map(|len| (longest-len-allowed).max(0.)).collect();
        let skew = (longest-shortest) * delay_ps_per_mm;
        Ok(json!({"skew_ps":skew,"allowed_mismatch_mm":allowed,
            "minimum_extra_mm":additions,"pass":skew<=skew_limit_ps}))
    }),
    circuit!(wire_drop,
    "Check round-trip DC drop for equal copper conductors and find the thinnest AWG 0–40 meeting the drop limit only.", {
        awg: AWG => 22, one_way_mm: LENGTH_MM => 1500, current_a: AMPS => 1.5, temperature_c: TEMP_C => 40,
        max_drop_mv: range(0.001, 60000.) => 200
    }, {
        let loop_factor = copper(temperature_c) * 2. * one_way_mm * 0.001;
        let area = awg_area(awg);
        let r = loop_factor / area;
        let drop = 1000. * current_a * r;
        let thinnest = (0..=40).rev().find(|g| {
            1000.*current_a*(loop_factor/awg_area(f64::from(*g))) <= max_drop_mv
        });
        Ok(json!({"area_mm2":area,"loop_ohm":r,"drop_mv":drop,"loss_w":r*current_a.powi(2),
            "pass":drop<=max_drop_mv,"thinnest_awg":thinnest,
            "assumption":"Nominal bare AWG area. Verify ampacity, terminations and thermal limits independently."}))
    }),
    circuit!(bundle_fill,
    "Check insulated cable area fill and largest cable fit in a round sleeve. Cross-section screen only.", {
        outside_diameters_mm: List(range(0.001, 1000.), 1) => [1.2, 1.2, 2.5],
        sleeve_id_mm: range(0.001, 1e4) => 6, max_fill_fraction: range(0.001, 1.) => 0.4
    }, {
        let sum_sq: f64 = outside_diameters_mm.iter().map(|d| d*d).sum();
        let largest = outside_diameters_mm.iter().copied().fold(0., f64::max);
        let fill = sum_sq/sleeve_id_mm.powi(2);
        Ok(json!({"occupied_mm2":PI*sum_sq/4.,"fill_fraction":fill,
            "minimum_id_by_area_mm":(sum_sq/max_fill_fraction).sqrt(),
            "largest_fits":largest<=sleeve_id_mm,"within_fill_limit":fill<=max_fill_fraction,
            "assumption":"Area alone cannot verify circle packing or installation clearance."}))
    }),
    circuit!(connector_contacts,
    "Budget parallel connector contacts per polarity from a derated contact limit and estimate round-trip mated contact loss.", {
        load_a: AMPS => 5, rated_a_per_contact: AMPS => 3, derating_factor: range(0.001, 1.) => 0.8,
        contacts_per_polarity: count(1, 1000) => 3, contact_mohm: range(0.001, 10000.) => 15
    }, {
        let allowed = rated_a_per_contact * derating_factor;
        let each = load_a / contacts_per_polarity;
        let r = 2. * contact_mohm * 0.001 / contacts_per_polarity;
        Ok(json!({"derated_a_per_contact":allowed,"current_per_contact_a":each,
            "minimum_contacts_per_polarity":(load_a/allowed).ceil() as u64,
            "loop_drop_mv":1000.*load_a*r,"total_contact_loss_w":load_a.powi(2)*r,
            "pass":each<=allowed,"assumption":"Equal current sharing in each polarity. Confirm parallel use with manufacturer."}))
    }),
    circuit!(harness_stock,
    "Budget a production run of one wire type from cut lengths including procurement spare, copper mass and wire cost.", {
        cut_lengths_mm: List(LENGTH_MM, 1) => [300, 450, 280], awg: AWG => 24, assemblies: count(1, 1000000) => 100,
        spare_fraction: FRACTION => 0.1, cost_per_m: range(0., 1e6) => 0.4
    }, {
        let per_unit = cut_lengths_mm.iter().sum::<f64>() * 0.001;
        let used = per_unit * assemblies;
        let stock = used * (1.+spare_fraction);
        Ok(json!({"per_assembly_m":per_unit,"net_m":used,"purchase_m":stock,
            "net_copper_g":used * awg_area(awg) * 8.96,"purchase_cost":stock*cost_per_m}))
    }),
];
