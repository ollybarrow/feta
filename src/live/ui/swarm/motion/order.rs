//! Presentation order only. Use broad construction cues when a team named
//! the parts. Otherwise keep the spatial planner's existing order.
use super::{Group, LivePart};

#[derive(PartialEq, Eq, PartialOrd, Ord, Clone, Copy)]
enum Layer {
    Support,
    Mechanism,
    Rolling,
    Structure,
    Skin,
    Detail,
    Trim,
}

fn layer(name: &str) -> Layer {
    use Layer::*;
    let name = name.to_ascii_lowercase();
    let mut field = Structure;
    for token in name.split(|c: char| !c.is_ascii_alphanumeric()) {
        field = match token {
            "frame" | "chassis" | "base" | "leg" | "brace" | "stand" | "cradle" | "spine"
            | "axle" | "post" | "support" | "subframe" | "beam" | "diagonal" | "mast"
            | "pillar" | "fork" | "bars" | "headstock" | "hub" | "bracket" | "steerer" => Support,
            "motor" | "engine" | "sump" | "cylinder" | "gearbox" | "piston" | "spring"
            | "shaft" | "pivot" | "mount" | "housing" | "bearing" | "barrel" | "crank"
            | "linkage" | "pump" => Mechanism,
            "tire" | "tyre" | "carcass" | "wheel" | "shoulder" | "rim" | "roller" => Rolling,
            "shell" | "body" | "cover" | "panel" | "skin" | "case" | "tank" | "seat"
            | "bagbody" | "cabinet" | "shade" | "header" | "silencer" | "roof" | "hood"
            | "door" | "lid" => Skin,
            "mirror" | "screen" | "welt" | "cable" | "hose" | "wire" | "strap" | "bands"
            | "glass" | "grille" | "grip" | "trim" | "switch" | "knob" | "handle" | "leather"
            | "bowden" => Detail,
            "screw" | "pin" | "bolt" | "bolts" | "washer" | "cap" | "nut" | "rivet" | "badge"
            | "stitch" | "logo" | "letter" | "decal" | "stripe" | "mark" | "label" => Trim,
            _ if token.contains("stitch") || token.contains("coachline") => Trim,
            _ => field,
        };
    }
    field
}

pub(super) fn arrange(job: &mut [Group], nodes: &[LivePart]) {
    // Judge each group by its main shape rather than its smallest fittings.
    let bulk = |i: usize| {
        let [x, y, z] = nodes[i].extent;
        (x * y + y * z + z * x).to_bits()
    };
    job.sort_by_cached_key(|g| {
        let main = g.indices.iter().copied().max_by_key(|&i| bulk(i)).unwrap();
        layer(&nodes[main].name)
    });
}

#[test]
fn mounts_precede_the_skin_and_decoration_follows_it() {
    assert!(layer("front.FRAME.03") < layer("outer.shell"));
    assert!(layer("outer.shell") < layer("outer.shell.decal.01"));
    assert!(layer("base") < layer("base.mount.washer"));
    assert!(layer("left.001") == layer("right.002"));
}
