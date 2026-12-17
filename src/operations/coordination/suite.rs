//! Fixed recipes make the benchmark insensitive to edits in the live scene.
//! The adapter sees only prompts and field names. Every reference value comes
//! from a local calculation on a problem we construct, never from the adapter.
mod scenes;

use super::{operations, Fault, Session};
use scenes::{beam, clearance};
use serde_json::{json, Value};

pub(super) const VERSION: &str = "feta-engineering-v1";
pub(super) const TOLERANCE: f64 = 0.001;

pub(super) struct Case {
    pub id: &'static str,
    pub prompt: String,
    pub tool: &'static str,
    pub answers: Value,
}

impl Case {
    pub fn public(&self) -> Value {
        let fields = self.answers.as_object().unwrap().keys().collect::<Vec<_>>();
        json!({"id":self.id,"prompt":self.prompt,"fields":fields})
    }
}

// The generator and draw order are part of the versioned task definition.
struct Generator(u32);
impl Generator {
    fn between(&mut self, lo: u32, hi: u32) -> u32 {
        self.0 = self.0.wrapping_mul(1664525).wrapping_add(1013904223);
        lo + ((self.0 as u64 * (hi - lo + 1) as u64) >> 32) as u32
    }
}

fn solve(tool: &str, input: Value) -> Result<Value, Fault> {
    operations::run(&mut Session::default(), tool, input)
}

fn rail(g: &mut Generator) -> Result<Case, Fault> {
    let count = g.between(4, 12);
    let margin = g.between(9, 25);
    let pitch = g.between(18, 46);
    let height = g.between(8, 20);
    let depth = g.between(2, 6);
    let tool = "make_mounting_rail";
    let result = solve(
        tool,
        json!({"width_mm":20,"height_mm":height,"margin_mm":margin,
        "pitch_mm":pitch,"count":count,"bore_mm":5,"seat_mm":9,"seat_depth_mm":depth}),
    )?;
    let p = &result["parameters"];
    Ok(Case{id:"rail",tool,
        prompt:format!("A {height} mm thick rail has {count} counterbores at {pitch} mm pitch with {margin} mm from each end to its nearest bore centre. Each counterbore is {depth} mm deep. Find overall length and remaining floor thickness beneath the seat."),
        answers:json!({"lengthMm":p["length_mm"],"floorMm":p["floor_mm"]})})
}

fn section(g: &mut Generator) -> Result<Case, Fault> {
    let width = g.between(30, 75);
    let height = g.between(20, 48);
    let wall = g.between(1, 5);
    let tool = "profile_box_tube";
    let result = solve(
        tool,
        json!({"width_mm":width,"height_mm":height,"wall_mm":wall}),
    )?;
    Ok(Case{id:"tube",tool,
        prompt:format!("A rectangular hollow section has sharp corners, {width} x {height} mm outer dimensions and {wall} mm uniform wall. Find metal area and total boundary length including both contours."),
        answers:json!({"areaMm2":result["measurements"]["area_mm2"],"perimeterMm":result["measurements"]["perimeter_mm"]})})
}

fn wire(g: &mut Generator) -> Result<Case, Fault> {
    let length = g.between(600, 3000);
    let current = g.between(1, 5);
    let limit = g.between(90, 280);
    let tool = "electrical_wire_drop";
    let input = |awg: u32| {
        json!({"one_way_mm":length,"current_a":current,"temperature_c":20,
        "max_drop_mv":limit,"awg":awg})
    };
    let choice = solve(tool, input(20))?["thinnest_awg"]
        .as_u64()
        .ok_or("benchmark wire has no solution")? as u32;
    let result = solve(tool, input(choice))?;
    Ok(Case{id:"wire",tool,
        prompt:format!("An equal pair of copper wires at 20 C carries {current} A to a load {length} mm away (one way). Ignore contacts. Find the largest integer AWG from 0 to 40 with round-trip drop at most {limit} mV and the drop in mV for that gauge. Resistivity is 0.017241 ohm mm²/m. Diameter in mm is 0.127 * 92^((36-AWG)/39)."),
        answers:json!({"awg":choice,"dropMv":result["drop_mv"]})})
}

fn gear(g: &mut Generator) -> Result<Case, Fault> {
    let pinion = g.between(18, 36);
    let ratio = g.between(2, 5);
    let module = g.between(1, 3);
    let tool = "mech_spur_pair";
    let result = solve(
        tool,
        json!({"moduleMm":module,"driverTeeth":pinion,"drivenTeeth":pinion*ratio,
        "driverRpm":900,"inputTorqueNm":4,"pressureAngleDeg":20}),
    )?;
    let distance = &result["centerDistanceMm"];
    Ok(Case{id:"gears",tool,
        prompt:format!("An unshifted external spur pair of module {module} mm at {distance} mm centre distance needs an exact {ratio}:1 reduction. Find the number of teeth on each wheel."),
        answers:json!({"driverTeeth":pinion,"drivenTeeth":pinion*ratio})})
}

fn layout(g: &mut Generator) -> Result<Case, Fault> {
    let w = g.between(40, 90);
    let h = g.between(18, 50);
    let gap = g.between(2, 8);
    let tool = "print_bed_layout";
    let result = solve(
        tool,
        json!({"bedWidthMm":220,"bedDepthMm":180,"widthMm":w,"depthMm":h,
        "marginMm":5,"gapMm":gap,"copies":1}),
    )?;
    Ok(Case{id:"bed",tool,
        prompt:format!("Place {w} x {h} mm parts on a 220 x 180 mm bed. Leave 5 mm at each edge and {gap} mm between parts. Choose one common orientation, 0 or 90 degrees, for a rectangular grid. Maximise capacity. Prefer 0 on ties."),
        answers:json!({"capacity":result["capacity"],"rotationDeg":result["rotationDeg"]})})
}

fn fit(g: &mut Generator) -> Result<Case, Fault> {
    let shaft = g.between(6, 18);
    let gap = g.between(10, 35) as f64 / 100.;
    let over = g.between(2, 10) as f64 / 100.;
    let under = g.between(3, 15) as f64 / 100.;
    let tool = "print_fit_allowance";
    let result = solve(
        tool,
        json!({"shaftMm":shaft,"minGapMm":gap,"shaftBiasMm":over,
        "holeBiasMm":-under,"shaftToleranceMm":0.04,"holeToleranceMm":0.06}),
    )?;
    Ok(Case{id:"fit",tool,
        prompt:format!("A CAD shaft of diameter {shaft} mm prints {over} mm oversize and the hole prints {under} mm undersize. Add symmetric diameter tolerances of ±0.04 mm on the shaft and ±0.06 mm on the hole. Find the smallest CAD bore guaranteeing {gap} mm minimum diametral clearance, then the largest possible diametral gap at that bore."),
        answers:json!({"boreMm":result["holeCadMm"],"maxGapMm":result["gapRangeMm"][1]})})
}

pub(super) fn build(seed: u32) -> Result<Vec<Case>, Fault> {
    let mut g = Generator(seed);
    let cases = vec![
        rail(&mut g)?,
        section(&mut g)?,
        wire(&mut g)?,
        gear(&mut g)?,
        layout(&mut g)?,
        fit(&mut g)?,
        clearance(&mut g)?,
        beam(&mut g)?,
    ];
    for case in &cases {
        if case
            .answers
            .as_object()
            .unwrap()
            .values()
            .any(|v| !v.is_number())
        {
            return Err(format!("missing numeric reference for {}", case.id).into());
        }
    }
    Ok(cases)
}
