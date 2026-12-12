use super::{
    builder::Builder,
    transmission::{Drive, Rotor},
};
use serde_json::{json, Value};

fn rotor(r: &Rotor, b: &Builder) -> Value {
    json!({"axis":r.axis,"center":r.center,"teeth":r.teeth,"pitchRadius":r.radius,
            "parts":b.names(&r.members)})
}
fn gcd(a: usize, b: usize) -> usize {
    if b == 0 {
        a
    } else {
        gcd(b, a % b)
    }
}
pub fn bind(b: &mut Builder, drives: &[Drive]) {
    for (i, d) in drives.iter().enumerate() {
        let a = &d.driver;
        let c = &d.driven;
        let grouped = a
            .members
            .iter()
            .chain(&c.members)
            .any(|i| b.used.contains(i));
        b.features.push(json!({"kind":d.kind,"confidence":d.confidence,"ratio":d.ratio,
            "carrier":b.names(&d.carrier),"driver":rotor(a,b),"driven":rotor(c,b),"animated":!grouped,
            "evidence":if d.kind=="spur"{"Periodic tooth profiles, matching pitch and overlapping tip circles"}
                else{"Matched sprockets and a connecting loop"}}));
        if grouped {
            b.warnings.push(
                "A gear belongs to several inferred pairs. Only independent pairs were animated."
                    .into(),
            );
            continue;
        }
        let n = i + 1;
        let name = format!("input{n}");
        let turns = c.teeth / gcd(a.teeth, c.teeth);
        let keys = if turns <= 8 {
            json!([[0, 0], [6, 360 * turns]])
        } else {
            json!([[0, 0], [3, 360], [6, 0]])
        };
        b.joint(
            json!({"id":name,"kind":"hinge","axis":a.axis,"pivot":a.center,"keys":keys}),
            &a.members,
            None,
            350.,
        );
        b.joint(
            json!({"id":format!("output{n}"),"kind":"hinge","axis":c.axis,"pivot":c.center,
            "drive":{"joint":name,"ratio":d.ratio}}),
            &c.members,
            None,
            350. * d.ratio.abs(),
        );
        if d.kind == "spur" {
            b.checks.push(json!({"kind":"clearance","a":b.names(&a.members[..1]),"b":b.names(&c.members[..1]),"min":0.0}));
        } else {
            b.warnings.push("The contour links the sprocket speeds. The continuous belt surface remains stationary.".into());
        }
    }
}
