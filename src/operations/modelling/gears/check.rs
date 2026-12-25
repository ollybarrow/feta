use super::{json, Pair, Result, Value};
use crate::{
    collision::Collider,
    glb,
    inspect::import,
    model::{math::V, Mesh, Plane},
    operations::spatial,
};

const STEPS: usize = 16;

fn rotate(pair: &Pair, i: usize, t: f64) -> impl Fn(V) -> V {
    let [u, v, _] = pair.plane.axes();
    let (sin, cos) = (pair.turn(i) * t).sin_cos();
    let c = pair.center[i];
    move |mut p| {
        let (x, y) = (p[u] - c[u], p[v] - c[v]);
        p[u] = c[u] + x * cos - y * sin;
        p[v] = c[v] + x * sin + y * cos;
        p
    }
}

struct Gaps {
    radial: [f64; 2],
    flank: f64,
}

// Both gears are straight prisms over the same axial interval. Neither
// outline can contain the other. Their closest pair (including contact)
// therefore lies on the side walls. Skip the long cap triangles whose
// bounding boxes overlap many teeth at every step. Use the actual mesh
// walls even after packing, never the analytic pitch circles.
fn walls(mesh: &Mesh, axis: usize) -> Collider {
    let mut sides = Mesh {
        positions: mesh.positions.clone(),
        ..Default::default()
    };
    for face in mesh.indices.as_chunks::<3>().0 {
        let [a, b, c] = face.map(|i| mesh.positions[i as usize][axis]);
        if a != b || a != c {
            sides.indices.extend(face);
        }
    }
    Collider::new(&sides)
}

fn gaps(pair: &Pair, gears: [&Mesh; 2], pins: [&Mesh; 2]) -> Result<Gaps> {
    let mut radial = [0.; 2];
    let wheels = gears.map(|mesh| walls(mesh, pair.plane.axes()[2]));
    for i in 0..2 {
        if !spatial::inspect(gears[i])["volumeM3"].is_number() {
            return Err("gear must be a closed oriented solid".into());
        }
        radial[i] = wheels[i]
            .posed(|p| p)
            .closest(&Collider::new(pins[i]).posed(|p| p), f64::INFINITY)
            .ok_or("cannot measure bore clearance")?
            .distance;
        if !(pair.clearance..=pair.clearance + 0.00005).contains(&radial[i]) {
            return Err(format!(
                "bore clearance {:.6} mm outside tolerance for {:?}",
                radial[i] * 1000.,
                gears[i].name
            )
            .into());
        }
    }
    let mut flank = f64::INFINITY;
    for step in 0..=STEPS {
        let t = step as f64 / STEPS as f64;
        let a = wheels[0].posed(rotate(pair, 0, t));
        let b = wheels[1].posed(rotate(pair, 1, t));
        if let Some(hit) = a.closest(&b, flank) {
            flank = hit.distance;
        }
        if flank < pair.backlash / 4. {
            return Err(format!(
                "insufficient gear clearance at sample {step}, {:.6} mm",
                flank * 1000.
            )
            .into());
        }
    }
    if !flank.is_finite() {
        return Err("cannot measure gear clearance".into());
    }
    Ok(Gaps { radial, flank })
}

pub(super) fn measure(pair: &Pair, gears: [&Mesh; 2], pins: [&Mesh; 2]) -> Result<Value> {
    let mut parts = gears.to_vec();
    parts.extend(pins);
    let decoded = import::glb(&glb::packed(&parts)?)?;
    let find = |mesh: &Mesh| {
        decoded
            .meshes
            .iter()
            .find(|m| m.name == mesh.name)
            .ok_or("missing part in Packed gear export")
    };
    let native = gaps(pair, gears, pins)?;
    let packed = gaps(
        pair,
        [find(gears[0])?, find(gears[1])?],
        [find(pins[0])?, find(pins[1])?],
    )?;
    let wheels = [0, 1].map(|i| {
        let pitch = pair.module * pair.teeth[i] as f64;
        json!({"part":gears[i].name,"axle":pins[i].name,"teeth":pair.teeth[i],
            "pitchDiameterMm":pitch*1000.,"outsideDiameterMm":(pitch+2.*pair.module)*1000.,
            "boreDiameterMm":pair.bore[i]*2000.,"phaseDeg":pair.phase[i].to_degrees(),
            "nativeBoreGapMm":native.radial[i]*1000.,"packedBoreGapMm":packed.radial[i]*1000.})
    });
    let mut axis = [0.; 3];
    axis[pair.plane.axes()[2]] = if pair.plane == Plane::Xz { -1. } else { 1. };
    let [a, b] = gears.map(|m| format!("part:{}", m.name));
    let ratio = -(pair.teeth[0] as f64) / pair.teeth[1] as f64;
    let motion = json!({"name":"One tooth interval","duration":1,"fps":STEPS,"joints":[
        {"id":"input","kind":"hinge","parts":[a],"axis":axis,"pivot":pair.center[0],
         "keys":[[0,0],[1,pair.turn(0).to_degrees()]]},
        {"id":"output","kind":"hinge","parts":[b],"axis":axis,"pivot":pair.center[1],
         "drive":{"joint":"input","ratio":ratio}}],
        "checks":[{"kind":"clearance","a":[a],"b":[b],"min":pair.backlash/4.,"probe":pair.backlash*2.}]});
    Ok(
        json!({"wheels":wheels,"moduleMm":pair.module*1000.,"centerDistanceMm":pair.spacing*1000.,
        "ratio":ratio,"backlashMm":pair.backlash*1000.,"sampleCount":STEPS+1,
        "nativeGapMm":native.flank*1000.,"packedGapMm":packed.flank*1000.,"motion":motion}),
    )
}
