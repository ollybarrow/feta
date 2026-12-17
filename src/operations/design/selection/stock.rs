use super::Stock;

// Illustrative planning inputs in g/cm3, price/kg, MPa and degrees C.
pub(super) const STOCK: &[Stock] = &[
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
