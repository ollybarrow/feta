use super::*;

pub(super) const TOOLS: &[Spec] = &[
    circuit!(hold_up,
    "Size a hold-up capacitor under constant current with an instantaneous ESR drop and check available hold time.", {
        start_v: VOLTS => 5, minimum_v: VOLTS => 4.5, current_a: AMPS => 0.1, esr_mohm: range(0., 1e6) => 50,
        hold_ms: range(1e-6, 1e9) => 5, effective_uf: UF => 1500
    }, {
        if minimum_v >= start_v {
            return Err("minimum_v must be below start_v".into());
        }
        let step = esr_mohm * current_a * 0.001;
        let usable = start_v - minimum_v - step;
        let required = (usable > 0.).then(|| 1000. * current_a * hold_ms / usable);
        let available = (usable.max(0.) * effective_uf * 0.001) / current_a;
        Ok(json!({"esr_drop_v":step,"minimum_uf":required,"available_ms":available,
            "esr_feasible":usable>0.,"pass":available>=hold_ms}))
    }),
    circuit!(ldo_thermal,
    "Check LDO dropout and steady-state junction temperature including ground current and board thermal resistance.", {
        input_v: VOLTS => 5, output_v: VOLTS => 3.3, current_a: AMPS => 0.2, ground_ma: range(0., 1000.) => 1,
        dropout_v: LEVEL => 0.25, ambient_c: TEMP_C => 45, junction_limit_c: TEMP_C => 125,
        theta_ja_k_per_w: range(0.001, 1e4) => 100
    }, {
        if output_v > input_v {
            return Err("output_v cannot exceed input_v for a linear regulator".into());
        }
        let loss = (input_v-output_v) * current_a + input_v * ground_ma * 0.001;
        let junction = ambient_c + loss*theta_ja_k_per_w;
        let margin = input_v-output_v-dropout_v;
        Ok(json!({"dropout_margin_v":margin,"loss_w":loss,"junction_c":junction,
            "thermal_margin_c":junction_limit_c-junction,
            "pass":margin>=0. && junction<=junction_limit_c,
            "assumption":"At requested output. Recheck loss if the regulator drops out."}))
    }),
    circuit!(buck_ripple,
    "Estimate ideal buck inductor ripple, peak and RMS in continuous conduction and flag discontinuous operation.", {
        input_v: VOLTS => 12, output_v: VOLTS => 5, load_a: AMPS => 1,
        frequency_hz: HZ => 500000, inductance_uh: UH => 22
    }, {
        if input_v <= output_v {
            return Err("buck input_v must exceed output_v".into());
        }
        let duty = output_v / input_v;
        let ripple = (input_v-output_v) * duty * 1e6 / (inductance_uh*frequency_hz);
        let continuous = load_a >= ripple/2.;
        Ok(json!({"boundary_load_a":ripple/2., "continuous_or_boundary":continuous,
            "ccm":continuous.then(|| json!({"duty_fraction":duty,"ripple_pp_a":ripple,
                "peak_a":load_a+ripple/2., "valley_a":load_a-ripple/2.,
                "rms_a":(load_a.powi(2)+ripple.powi(2)/12.).sqrt()}))}))
    }),
    circuit!(battery_runtime,
    "Estimate duty-cycled runtime from usable battery energy, load-side active and sleep power, converter efficiency and idle drain.", {
        capacity_wh: range(1e-6, 1e5) => 10, usable_fraction: range(1e-6, 1.) => 0.8,
        active_w: range(1e-9, 1e4) => 2, sleep_w: range(0., 1e4) => 0.01,
        active_fraction: FRACTION => 0.1, efficiency: range(1e-6, 1.) => 0.9, idle_mw: range(0., 1e6) => 1
    }, {
        let load = active_fraction * active_w + (1.-active_fraction) * sleep_w;
        let battery = load/efficiency + idle_mw*0.001;
        if battery == 0. {
            return Err("average battery power must be positive".into());
        }
        Ok(json!({"average_load_w":load,"average_battery_w":battery,
            "usable_wh":capacity_wh*usable_fraction,"runtime_hours":capacity_wh*usable_fraction/battery}))
    }),
    circuit!(rail_budget,
    "Sum simultaneous DC rail loads and verify the supply retains a specified fraction of rated current in reserve.", {
        supply_v: VOLTS => 5, rating_a: AMPS => 2, loads_a: List(range(0., 100.), 1) => [0.25,0.5,0.75],
        reserve_fraction: range(0., 0.999) => 0.2
    }, {
        let total: f64 = loads_a.iter().sum();
        let usable = rating_a * (1.-reserve_fraction);
        Ok(json!({"total_a":total,"load_w":supply_v*total,"usable_a":usable,"margin_a":usable-total,
            "minimum_rating_a":total/(1.-reserve_fraction),"pass":usable >= total}))
    }),
    circuit!(heatsink,
    "Find the maximum sink-to-air thermal resistance after accounting for junction-to-case and thermal pad conduction.", {
        loss_w: range(1e-6, 1e4) => 5, ambient_c: TEMP_C => 40, junction_limit_c: TEMP_C => 125,
        theta_jc_k_per_w: range(0., 1e4) => 3, pad_mm: range(0., 100.) => 0.5,
        area_mm2: range(0.001, 1e6) => 100, conductivity_w_per_mk: range(0.001, 1e4) => 5
    }, {
        let pad = pad_mm * 1000. / (conductivity_w_per_mk * area_mm2);
        let budget = (junction_limit_c-ambient_c)/loss_w - theta_jc_k_per_w - pad;
        Ok(json!({"pad_k_per_w":pad,"max_sink_k_per_w":budget,"feasible":budget>0.,
            "assumption":"Steady one-dimensional flow through a uniform pad, negligible contact resistance."}))
    }),
    circuit!(coil_step,
    "Check the pickup time and steady heating of a linear RL coil driven by a voltage step from zero current.", {
        supply_v: VOLTS => 12, winding_ohm: OHMS => 120, inductance_uh: UH => 20000, pickup_a: AMPS => 0.08
    }, {
        let final_a = supply_v/winding_ohm;
        let tau_ms = inductance_uh*0.001/winding_ohm;
        let time = (pickup_a < final_a).then(|| -tau_ms * (-pickup_a/final_a).ln_1p());
        Ok(json!({"steady_current_a":final_a,"steady_power_w":supply_v*final_a,
            "time_constant_ms":tau_ms,"pickup_reachable":time.is_some(),"pickup_ms":time}))
    }),
    circuit!(capacitor_inrush,
    "Check first-order inrush, charging time and series resistance pulse energy for an initially empty capacitor.", {
        supply_v: VOLTS => 5, series_ohm: OHMS => 2, capacitance_uf: UF => 470,
        current_limit_a: AMPS => 3, target_fraction: range(0.001, 0.999999) => 0.95
    }, {
        let peak = supply_v/series_ohm;
        let energy = 0.5 * capacitance_uf * 1e-6 * supply_v.powi(2);
        Ok(json!({"peak_a":peak,"peak_power_w":peak*supply_v,"pass":peak <= current_limit_a,
            "charge_ms":-series_ohm*capacitance_uf*0.001*(-target_fraction).ln_1p(),
            "total_resistive_loss_j":energy,"minimum_series_ohm":supply_v/current_limit_a}))
    }),
];
