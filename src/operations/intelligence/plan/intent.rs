use super::Request;

// Select relevant tasks. A number in the brief never becomes an assumed
// engineering limit. The caller retains all criteria for review.
pub(super) fn infer(req: &Request) -> Vec<String> {
    let terms = std::iter::once(&req.brief)
        .chain(&req.requirements)
        .flat_map(|s| s.split(|c: char| !c.is_alphanumeric()))
        .map(str::to_lowercase)
        .collect::<std::collections::BTreeSet<_>>();
    let has = |words: &str| words.split_whitespace().any(|word| terms.contains(word));
    let wiring = has("wire wires wiring harness connector connectors cable cables usb pinout");
    let printing = has("print prints printing printable printed fdm stl 3mf");
    let motion = has("slide slider sliding motion hinge hinged joint animate moving");
    let structural = has("load loads stress deflection strength strain withstand kg newtons");
    let cad = has("cad parametric sketch sketches");
    let mates = has("mate mates assemble mating");
    let tolerance = has("tolerance tolerances stackup");
    let disassembly = has("disassembly disassemble exploded explode teardown");
    let electronics = has("pcb kicad circuit electronics electronic led");
    // Zero-contact is not a sensible acceptance test for mated faces,
    // connector pins, mounted components or the start of a removal path.
    let assembly = has("collision collisions clearance interference overlap")
        || (has("assembly fit fitment")
            && !(wiring || mates || electronics || disassembly || tolerance));
    [
        ("cad", cad),
        ("assembly", motion || assembly),
        ("mates", mates),
        ("tolerances", tolerance),
        ("disassembly", disassembly),
        ("electronics", electronics),
        ("wiring", wiring),
        ("motion", motion),
        ("structural", structural),
        ("printing", printing),
        (
            "rendering",
            has("render rendering renders 4k transparent photoreal photo"),
        ),
        (
            "visual",
            has("visual visually occlusion occluded visibility silhouette pixels pixel"),
        ),
    ]
    .into_iter()
    .filter(|(_, active)| *active)
    .map(|(name, _)| name.to_owned())
    .collect()
}
