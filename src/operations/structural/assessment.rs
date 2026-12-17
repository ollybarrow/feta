use super::{beam::Response, Bar, Material, Request};
use serde::Serialize;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Stress {
    at: f64,
    section_center_m: [f64; 3],
    moment_n_mm: f64,
    abs_shear_n: f64,
    bending_mpa: f64,
    shear_mpa: f64,
    von_mises_mpa: f64,
    pub(super) critical_fibres: &'static str,
}

pub(super) fn stresses(bar: &Bar, solution: &Response) -> Vec<Stress> {
    let mut sections: Vec<_> = solution
        .sections
        .iter()
        .map(|s| {
            let moment = s.moment * bar.length;
            let bending = moment.abs() * (bar.depth / 2.) / bar.inertia();
            let shear = 1.5 * s.shear / (bar.width * bar.depth);
            // Across a rectangle, von Mises squared is convex in squared fibre
            // distance. Its maximum occurs at the surface or the neutral axis.
            let neutral = 3_f64.sqrt() * shear;
            Stress {
                at: s.at,
                section_center_m: bar.point(s.at),
                moment_n_mm: moment,
                abs_shear_n: s.shear,
                bending_mpa: bending,
                shear_mpa: shear,
                von_mises_mpa: bending.max(neutral),
                critical_fibres: if bending >= neutral {
                    "outer_faces"
                } else {
                    "neutral_axis"
                },
            }
        })
        .collect();
    sections.sort_by(|a, b| b.von_mises_mpa.total_cmp(&a.von_mises_mpa));
    sections
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Check {
    pub(super) material: Material,
    pub(super) mass_g: f64,
    safety_factor: f64,
    pub(super) max_deflection_mm: f64,
    signed_peak_mm: f64,
    max_slope_rad: f64,
    pub(super) pass: bool,
    pub(super) failures: Vec<&'static str>,
}

pub(super) fn assess(
    req: &Request,
    bar: &Bar,
    sol: &Response,
    peak: &Stress,
    material: Material,
) -> Check {
    let rigidity = material.youngs_modulus_mpa * bar.inertia();
    let mass_g = bar.width * bar.depth * bar.length * material.density_kg_m3 / 1e6;
    let safety_factor = material.strength_mpa / peak.von_mises_mpa;
    let signed_peak_mm = sol.displacement * bar.length.powi(3) / rigidity;
    let max_deflection_mm = signed_peak_mm.abs();
    let max_slope_rad = sol.max_slope * bar.length.powi(2) / rigidity;
    let mut failures = Vec::new();
    if safety_factor < req.safety_factor {
        failures.push("strength");
    }
    if req.max_deflection_mm.is_some_and(|v| max_deflection_mm > v) {
        failures.push("deflection");
    }
    if req.max_mass_g.is_some_and(|v| mass_g > v) {
        failures.push("mass");
    }
    if max_deflection_mm > bar.length * 0.05 || max_slope_rad > 0.1 {
        failures.push("outside_linear_range");
    }
    Check {
        material,
        mass_g,
        safety_factor,
        max_deflection_mm,
        signed_peak_mm,
        max_slope_rad,
        pass: failures.is_empty(),
        failures,
    }
}
