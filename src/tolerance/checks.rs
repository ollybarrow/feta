use super::Interval;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;

type Sizes<'a> = BTreeMap<&'a str, Interval>;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Fit {
    pub name: String,
    kind: String,
    hole: String,
    shaft: Option<String>,
    fastener: Option<String>,
    min_clearance_mm: Option<f64>,
    max_clearance_mm: Option<f64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Stack {
    pub name: String,
    add: Vec<String>,
    #[serde(default)]
    subtract: Vec<String>,
    min_mm: Option<f64>,
    max_mm: Option<f64>,
}

fn size(sizes: &Sizes<'_>, name: &str) -> Result<Interval, String> {
    sizes
        .get(name)
        .copied()
        .ok_or_else(|| format!("unknown dimension {name:?}"))
}

// Subtracting a dimension swaps its lower and upper contributions.
impl Interval {
    fn subtract(self, other: Self) -> Self {
        Self {
            nominal_mm: self.nominal_mm - other.nominal_mm,
            min_mm: self.min_mm - other.max_mm,
            max_mm: self.max_mm - other.min_mm,
        }
    }
    fn validate(self, lower: Option<f64>, upper: Option<f64>) -> Result<Vec<String>, String> {
        if matches!((lower,upper),(Some(l),Some(h)) if l>h) {
            return Err("minimum limit exceeds maximum limit".into());
        }
        let mut issues = vec![];
        if let Some(l) = lower {
            if self.min_mm + EPS < l {
                issues.push(format!(
                    "Worst-case minimum {:.6} mm falls below {l} mm.",
                    self.min_mm
                ));
            }
        }
        if let Some(h) = upper {
            if self.max_mm - EPS > h {
                issues.push(format!(
                    "Worst-case maximum {:.6} mm exceeds {h} mm.",
                    self.max_mm
                ));
            }
        }
        Ok(issues)
    }
}

// Tolerance in mm for decimal round-off at a limit. Line-to-line
// contact does not constitute guaranteed clearance or interference.
const EPS: f64 = 1e-9;

impl Fit {
    pub fn check(&self, sizes: &Sizes<'_>) -> Result<Value, String> {
        let hole = size(sizes, &self.hole)?;
        let (shaft, drill) = match (&self.shaft, &self.fastener) {
            (Some(key), None) if key != &self.hole => (size(sizes, key)?, None),
            (None, Some(screw)) if self.kind == "fastener" => {
                // Basic major diameter and common medium clearance drill, mm.
                let (major, drill) = match screw.as_str() {
                    "M2" => (2., 2.4),
                    "M2.5" => (2.5, 2.9),
                    "M3" => (3., 3.4),
                    "M4" => (4., 4.5),
                    "M5" => (5., 5.5),
                    "M6" => (6., 6.6),
                    "M8" => (8., 9.),
                    "M10" => (10., 11.),
                    "M12" => (12., 13.5),
                    _ => {
                        return Err(format!(
                            "unknown screw {screw:?}. Use a shaft dimension for other sizes."
                        ))
                    }
                };
                (
                    Interval {
                        nominal_mm: major,
                        min_mm: major,
                        max_mm: major,
                    },
                    Some(drill),
                )
            }
            _ => {
                return Err(
                    "use a distinct shaft dimension or a metric fastener for kind fastener".into(),
                )
            }
        };
        let gap = hole.subtract(shaft);
        let actual = if gap.min_mm > EPS {
            "clearance"
        } else if gap.max_mm < -EPS {
            "interference"
        } else if gap.min_mm < -EPS && gap.max_mm > EPS {
            "transition"
        } else {
            "possible_contact"
        };
        let expected = match self.kind.as_str() {
            "clearance" | "sliding" | "fastener" => "clearance",
            "press" | "interference" => "interference",
            "transition" => "transition",
            _ => return Err(format!("unsupported fit kind {:?}", self.kind)),
        };
        let mut issues = gap.validate(self.min_clearance_mm, self.max_clearance_mm)?;
        if actual != expected {
            issues.push(format!(
                "Expected {expected}, found {} over {:.6} to {:.6} mm.",
                actual.replace('_', " "),
                gap.min_mm,
                gap.max_mm
            ));
        }
        Ok(json!({
            "kind": self.kind, "hole": self.hole, "shaft": self.shaft, "fastener": self.fastener,
            "suggested_drill_mm": drill, "actual": actual,
            "nominal_mm": gap.nominal_mm, "min_mm": gap.min_mm, "max_mm": gap.max_mm,
            "min_clearance_mm": self.min_clearance_mm, "max_clearance_mm": self.max_clearance_mm,
            "pass": issues.is_empty(), "issues": issues
        }))
    }
}

impl Stack {
    pub fn check(&self, sizes: &Sizes<'_>) -> Result<Value, String> {
        if self.add.is_empty() || self.add.len() + self.subtract.len() > 512 {
            return Err(
                "expected at least one positive dimension and at most 512 total terms".into(),
            );
        }
        if self.min_mm.is_none() && self.max_mm.is_none() {
            return Err("stack needs min_mm or max_mm".into());
        }
        let mut total = Interval::default();
        for key in &self.add {
            let term = size(sizes, key)?;
            total.nominal_mm += term.nominal_mm;
            total.min_mm += term.min_mm;
            total.max_mm += term.max_mm;
        }
        for key in &self.subtract {
            total = total.subtract(size(sizes, key)?);
        }
        let issues = total.validate(self.min_mm, self.max_mm)?;
        Ok(
            json!({"kind":"stack","nominal_mm":total.nominal_mm,"min_mm":total.min_mm,"max_mm":total.max_mm,
            "add":self.add,"subtract":self.subtract,"lower_limit_mm":self.min_mm,"upper_limit_mm":self.max_mm,
            "pass":issues.is_empty(),"issues":issues}),
        )
    }
}
