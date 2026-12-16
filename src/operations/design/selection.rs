//! Conservative first-pass selection. No strength, sealing or price result
//! here substitutes for verification of the actual joint and stock.
use super::{Fault, Value};
use serde::Deserialize;
use serde_json::json;

struct Stock {
    name: &'static str,
    processes: &'static [&'static str],
    density: f64,
    price: f64,
    strength: f64,
    max_temp: f64,
    metal: bool,
}

// Illustrative planning inputs in g/cm3, price/kg, MPa and degrees C.
const STOCK: &[Stock] = &[
    Stock {
        name: "pla",
        processes: &["fdm"],
        density: 1.24,
        price: 20.,
        strength: 45.,
        max_temp: 45.,
        metal: false,
    },
    Stock {
        name: "petg",
        processes: &["fdm"],
        density: 1.27,
        price: 24.,
        strength: 40.,
        max_temp: 65.,
        metal: false,
    },
    Stock {
        name: "abs",
        processes: &["fdm", "injection_moulding"],
        density: 1.04,
        price: 28.,
        strength: 35.,
        max_temp: 80.,
        metal: false,
    },
    Stock {
        name: "acetal",
        processes: &["cnc", "injection_moulding"],
        density: 1.41,
        price: 32.,
        strength: 55.,
        max_temp: 90.,
        metal: false,
    },
    Stock {
        name: "aluminum_6061_t6",
        processes: &["cnc", "laser", "sheet_metal"],
        density: 2.70,
        price: 11.,
        strength: 276.,
        max_temp: 120.,
        metal: true,
    },
    Stock {
        name: "steel_s235",
        processes: &["cnc", "laser", "sheet_metal"],
        density: 7.85,
        price: 5.,
        strength: 235.,
        max_temp: 200.,
        metal: true,
    },
];

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Needs {
    process: Option<String>,
    material: Option<String>,
    peak_c: Option<f64>,
    stress_mpa: Option<f64>,
    axial_n: Option<f64>,
    shear_n: Option<f64>,
    safety_factor: Option<f64>,
    bolts: Option<u32>,
    grip_mm: Option<f64>,
    min_clearance_mm: Option<f64>,
    diameter_error_mm: Option<f64>,
    price_per_kg: Option<f64>,
    volume_cm3: Option<f64>,
}

pub(super) fn properties() -> Value {
    let names: Vec<_> = STOCK.iter().map(|m| m.name).collect();
    json!({
        "process":{"type":"string","enum":["fdm","cnc","laser","sheet_metal","injection_moulding"]},
        "material":{"type":"string","enum":names},
        "peakC":{"type":"number","minimum":0,"maximum":500,"default":35},
        "stressMpa":{"type":"number","minimum":0,"maximum":10000,"description":"Required uniaxial stock stress before the safety factor."},
        "axialN":{"type":"number","minimum":0,"maximum":1e8,"description":"Total joint tension, equally distributed."},
        "shearN":{"type":"number","minimum":0,"maximum":1e8,"description":"Total joint shear, equally distributed."},
        "safetyFactor":{"type":"number","minimum":1,"maximum":100,"default":2},
        "bolts":{"type":"integer","minimum":1,"maximum":128,"default":4},
        "gripMm":{"type":"number","minimum":0.1,"maximum":1000,"description":"Thickness of the clamped stack excluding the nut."},
        "minClearanceMm":{"type":"number","minimum":0,"maximum":10,"description":"Worst-case diametral gap."},
        "diameterErrorMm":{"type":"number","minimum":0,"maximum":5,"description":"Symmetric diameter error on each mating feature."},
        "pricePerKg":{"type":"number","minimum":0,"maximum":1e6,"description":"Override the stock price for a specified material."},
        "volumeCm3":{"type":"number","minimum":0,"maximum":1e9}
    })
}

fn number(v: Option<f64>, default: f64, min: f64, max: f64, key: &str) -> Result<f64, Fault> {
    let x = v.unwrap_or(default);
    if !(min..=max).contains(&x) {
        return Err(format!("{key} must be between {min} and {max}").into());
    }
    Ok(x)
}

pub(super) fn select(args: Value) -> Result<Value, Fault> {
    if args
        .as_object()
        .is_none_or(|x| x.values().any(Value::is_null))
    {
        return Err("supply engineering needs as an object without nulls".into());
    }
    let needs: Needs = serde_json::from_value(args)?;
    let safety = number(needs.safety_factor, 2., 1., 100., "safetyFactor")?;
    let temp = number(needs.peak_c, 35., 0., 500., "peakC")?;
    let stress = number(needs.stress_mpa, 0., 0., 10000., "stressMpa")?;
    let axial = number(needs.axial_n, 0., 0., 1e8, "axialN")?;
    let shear = number(needs.shear_n, 0., 0., 1e8, "shearN")?;
    let grip = number(needs.grip_mm, 6., 0.1, 1000., "gripMm")?;
    let volume = number(needs.volume_cm3, 1., 0., 1e9, "volumeCm3")?;
    let clearance = number(needs.min_clearance_mm, 0.2, 0., 10., "minClearanceMm")?;
    let bolts = needs.bolts.unwrap_or(4);
    if !(1..=128).contains(&bolts) {
        return Err("bolts must be from 1 to 128".into());
    }
    if needs
        .material
        .as_ref()
        .is_some_and(|n| !STOCK.iter().any(|m| m.name == n))
    {
        return Err("unknown stock material".into());
    }
    if needs
        .process
        .as_ref()
        .is_some_and(|p| !STOCK.iter().any(|m| m.processes.contains(&p.as_str())))
    {
        return Err("unknown manufacturing process".into());
    }
    if needs.price_per_kg.is_some() && needs.material.is_none() {
        return Err("choose a material before overriding its price".into());
    }
    let mut options = Vec::new();
    for m in STOCK {
        if needs.material.as_ref().is_some_and(|n| n != m.name) {
            continue;
        }
        let price = number(needs.price_per_kg, m.price, 0., 1e6, "pricePerKg")?;
        for &process in m.processes {
            if needs.process.as_ref().is_some_and(|p| p != process) {
                continue;
            }
            let (tol, wall) = match process {
                "fdm" => (0.15, 1.2),
                "cnc" => (0.05, 1.0),
                "laser" => (0.1, 0.8),
                "sheet_metal" => (0.15, 0.8),
                _ => (0.1, 1.5),
            };
            let error = number(needs.diameter_error_mm, tol, 0., 5., "diameterErrorMm")?;
            let mut failures = Vec::new();
            if temp > m.max_temp {
                failures.push("temperature");
            }
            if stress * safety > m.strength {
                failures.push("stock_strength");
            }
            options.push(
                json!({"material":m.name,"process":process,"metal":m.metal,"densityGcm3":m.density,
                "pricePerKg":price,"costPerCm3":m.density*price/1000.,"maxC":m.max_temp,
                "nominalStrengthMpa":m.strength,"diameterErrorMm":error,"minWallMm":wall,
                "failures":failures,"pass":failures.is_empty()}),
            );
        }
    }
    options.sort_by(|a, b| {
        a["costPerCm3"]
            .as_f64()
            .unwrap()
            .total_cmp(&b["costPerCm3"].as_f64().unwrap())
    });
    let stock = options.iter().find(|v| v["pass"] == true);
    // ISO metric coarse tensile stress areas. 640 MPa is the nominal
    // yield stress for class 8.8. Conservatively use thread area in shear.
    let demand = axial.hypot(3_f64.sqrt() * shear) * safety / f64::from(bolts);
    let mut bolt = None;
    if let Some(stock) = stock {
        let tol = stock["diameterErrorMm"].as_f64().unwrap();
        for (diameter, pitch, area, nut, flats) in [
            (3., 0.5, 5.03, 2.4, 5.5),
            (4., 0.7, 8.78, 3.2, 7.),
            (5., 0.8, 14.2, 4.7, 8.),
            (6., 1., 20.1, 5.2, 10.),
            (8., 1.25, 36.6, 6.8, 13.),
            (10., 1.5, 58., 8.4, 16.),
            (12., 1.75, 84.3, 10.8, 18.),
        ] {
            // Keep a nominal radial land on both sides of the largest
            // clearance hole for a hex head and matching nut, no washer.
            let hole = diameter + clearance + 2. * tol;
            let land = (flats - (hole + tol)) / 2.;
            if demand > 640. * area || diameter <= tol || land < 0.15 * diameter {
                continue;
            }
            let length = [
                6, 8, 10, 12, 16, 20, 25, 30, 35, 40, 45, 50, 55, 60, 65, 70, 75, 80, 90, 100, 110,
                120, 140, 160, 180, 200,
            ]
            .into_iter()
            .find(|v| f64::from(*v) >= grip + nut + 2. * pitch);
            let Some(length) = length else { continue };
            bolt = Some(
                json!({"designation":format!("M{diameter} x {length}"),"count":bolts,"diameterMm":diameter,
                "lengthMm":length,"pitchMm":pitch,"nutHeightMm":nut,"stressAreaMm2":area,
                "factoredStressMpa":demand/area,"holeMm":hole,"acrossFlatsMm":flats,"nominalLandMm":land,
                "clearanceRangeMm":[clearance,clearance+4.*tol]}),
            );
            break;
        }
    }
    let mut report = json!({"pass":bolt.is_some(),"selected":stock,"fastener":bolt,"candidates":options,
        "safetyFactor":safety,"factoredLoadPerBoltN":demand,"reason":if stock.is_none() {"no_suitable_stock"} else if bolt.is_none() {"no_suitable_fastener"} else {"selected"},
        "assumptions":["Illustrative solid stock properties and material-only price. Confirm supplier values and process capability.",
            "Class 8.8 bolts with equal static load, one nut and two exposed pitches. Assume hex heads and nuts with radial land of at least 15% of shank diameter at nominal flats. Check actual bearing faces, preload, fatigue and thread engagement separately."]});
    if let Some(stock) = stock.filter(|_| needs.volume_cm3.is_some()) {
        report["solidMassG"] = json!(volume * stock["densityGcm3"].as_f64().unwrap());
        report["materialCost"] = json!(volume * stock["costPerCm3"].as_f64().unwrap());
    }
    Ok(report)
}
