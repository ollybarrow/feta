//! One-way distance from measured world coordinates to a named mesh surface.
use super::{delivery, tool, Fault, Session};
use crate::{
    collision::Collider,
    inspect::import,
    model::{
        math::{scale, sub, within_tolerance, V},
        valid_name, Mesh, Unit,
    },
    session::MAX_VERTICES,
};
use serde::Deserialize;
use serde_json::{json, Value};

pub(super) const MAX_POINTS: usize = 16_384;

pub(super) fn descriptors() -> Vec<Value> {
    let mut unit = crate::protocol::schema()["properties"]["unit"].clone();
    unit["default"] = json!("m");
    unit["description"] =
        json!("Unit for the world-space XYZ points and tolerance. Results are in mm.");
    let mut d = tool(
        "measure_surface_error",
        "Measure unsigned reference point distances to one part's triangles. Check both live geometry and its decoded Packed export, or only a supplied static GLB. Pass requires every sample within tolerance on every checked surface. Reports RMS, p95, maximum and worst point with zero-based index and deltaMm (reference minus closest). Unmeasured areas are unchecked.",
        json!({
            "name":{"type":"string","minLength":1,"maxLength":128,"description":"Exact part name."},
            "unit":unit,
            "points":{"type":"array","minItems":1,"maxItems":MAX_POINTS,
                "description":"Registered reference XYZ triples in world coordinates. Maximum magnitude per coordinate is 1e9 metres.",
                "items":{"type":"array","minItems":3,"maxItems":3,"items":{"type":"number"}}},
            "tolerance":{"type":"number","minimum":0,"description":"Maximum allowed deviation in the input unit, up to 1e9 metres."},
            "includeSamples":{"type":"boolean","default":false,
                "description":"Return samples with errorMm and deltaMm in input order for correction or a deviation map."},
            "glbBase64":{"type":"string","minLength":1,"contentEncoding":"base64",
                "contentMediaType":"model/gltf-binary","description":"Optional self-contained static GLB. Overrides the live scene."}
        }),
        &["name","points","tolerance"],
    );
    d["inputSchema"]["examples"] = json!([{
        "name":"bar","unit":"mm","points":[[0,50,0],[240,50,15],[500,0,0]],"tolerance":0.1
    }]);
    vec![d]
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Check {
    pub name: String,
    pub points: Vec<V>,
    tolerance: f64,
    #[serde(default)]
    unit: Unit,
}

fn validate(points: &[V], tolerance: f64) -> Result<(), &'static str> {
    if !(1..=MAX_POINTS).contains(&points.len()) {
        return Err("supply 1 to 16384 reference points");
    }
    if !(0.0..=1e9).contains(&tolerance) {
        return Err("tolerance must be between 0 and 1e9 metres");
    }
    if points.iter().flatten().any(|v| !(-1e9..=1e9).contains(v)) {
        return Err("reference coordinates must be within ±1e9 metres");
    }
    Ok(())
}

/// Inputs are in metres, including the tolerance. Use exact triangle queries
/// even outside tolerance so failing reports can still guide a correction.
pub(super) fn measure(mesh: &Mesh, points: &[V], tolerance: f64) -> Result<Value, String> {
    measure_batch(mesh, points, tolerance, false)
}

pub(super) fn closest(mesh: &Mesh, points: &[V]) -> Result<Vec<(f64, V)>, &'static str> {
    if mesh.positions.len() > MAX_VERTICES || mesh.indices.len() / 3 > 2 * MAX_VERTICES {
        return Err("selected surface exceeds 1 million vertices or 2 million triangles");
    }
    let collider = Collider::new(mesh);
    let surface = collider.posed(std::convert::identity);
    let mut budget = 8_000_000;
    points
        .iter()
        .map(|&p| surface.closest_point(p, &mut budget))
        .collect()
}

fn measure_batch(
    mesh: &Mesh,
    points: &[V],
    tolerance: f64,
    include_samples: bool,
) -> Result<Value, String> {
    validate(points, tolerance)?;
    let mut samples = Vec::new();
    let mut errors = Vec::with_capacity(points.len());
    let mut sum2 = 0.;
    let mut outside = 0;
    let mut worst = 0;
    let mut witness = [0.; 3];
    for (i, (distance, closest)) in closest(mesh, points)?.into_iter().enumerate() {
        let point = points[i];
        if i == 0 || distance > errors[worst] {
            worst = i;
            witness = closest;
        }
        if include_samples {
            samples
                .push(json!({"errorMm":distance*1000.,"deltaMm":scale(sub(point, closest),1000.)}));
        }
        errors.push(distance);
        sum2 += distance * distance;
        if !within_tolerance(point, closest, distance, tolerance) {
            outside += 1;
        }
    }
    errors.sort_unstable_by(f64::total_cmp);
    let p95 = (95 * points.len()).div_ceil(100) - 1;
    let mut result = json!({
        "pass":outside == 0, "outsideTolerance":outside,
        "maxErrorMm":errors[points.len()-1] * 1000.,
        "rmsErrorMm":(sum2 / points.len() as f64).sqrt() * 1000.,
        "p95ErrorMm":errors[p95] * 1000.,
        "worst":{"index":worst,"referenceMm":scale(points[worst],1000.),
            "closestMm":scale(witness,1000.),"deltaMm":scale(sub(points[worst],witness),1000.)}
    });
    if include_samples {
        result["samples"] = Value::Array(samples);
    }
    Ok(result)
}

impl Check {
    pub fn normalize(&mut self) -> Result<(), Fault> {
        if !valid_name(&self.name) {
            return Err("invalid part name".into());
        }
        let factor = self.unit.metres();
        self.tolerance *= factor;
        for point in &mut self.points {
            *point = scale(*point, factor);
        }
        validate(&self.points, self.tolerance)?;
        Ok(())
    }

    pub fn native(&self, meshes: &[&Mesh], samples: bool) -> Result<Value, Fault> {
        let mesh = meshes
            .iter()
            .find(|m| m.name == self.name)
            .ok_or_else(|| format!("unknown part {:?}", self.name))?;
        Ok(measure_batch(mesh, &self.points, self.tolerance, samples)?)
    }

    pub fn compare(
        &self,
        live: Option<&[&Mesh]>,
        decoded: &[Mesh],
        samples: bool,
    ) -> Result<Value, Fault> {
        let check = |mesh: &Mesh| measure_batch(mesh, &self.points, self.tolerance, samples);
        let mut report = json!({
            "name":self.name,"pointCount":self.points.len(),"toleranceMm":self.tolerance * 1000.
        });
        if let Some(meshes) = live {
            report["native"] = self.native(meshes, samples)?;
        }
        let mesh = decoded
            .iter()
            .find(|m| m.name == self.name)
            .ok_or_else(|| format!("GLB has no part {:?}", self.name))?;
        let result = check(mesh)?;
        report["pass"] =
            json!(result["pass"] == true && (live.is_none() || report["native"]["pass"] == true));
        report[if live.is_none() {
            "delivered"
        } else {
            "packed"
        }] = result;
        Ok(report)
    }
}

pub(super) fn run(s: &Session, _: &str, mut args: Value) -> Result<Value, Fault> {
    let obj = args.as_object_mut().ok_or("expected arguments")?;
    let supplied = obj.remove("glbBase64");
    let samples = obj.remove("includeSamples").is_some_and(|v| v == true);
    let mut check: Check = serde_json::from_value(args)?;
    check.normalize()?;
    let live = supplied.is_none().then(|| s.meshes());
    let mut source = json!({});
    if let Some(glb) = supplied {
        source["glbBase64"] = glb;
    }
    let glb = import::glb(&delivery::model(s, &source, false)?)?;
    check.compare(live.as_deref(), &glb.meshes, samples)
}
