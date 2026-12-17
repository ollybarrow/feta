use super::INDEX;
use std::{collections::BTreeSet, sync::LazyLock};

// Preserve domain terms such as "press", "axis", "radius" and "analysis".
// Inflections that change the stem need an explicit form.
fn normalize(word: &str) -> &str {
    match word {
        "disassemble" | "disassembling" | "disassembled" => "disassembly",
        "exploded" | "exploding" => "explode",
        "separated" | "separating" | "separation" => "separate",
        "collides" | "colliding" | "collide" => "collision",
        "printed" | "printing" => "print",
        "rendered" | "rendering" => "render",
        "wires" | "wired" | "wiring" => "wire",
        "routing" | "routed" => "route",
        "moving" | "moves" => "move",
        "animated" | "animating" | "animation" => "animate",
        "extrusion" | "extruding" => "extrude",
        "assemblies" | "assemble" => "assembly",
        "copies" => "copy",
        "meshes" => "mesh",
        "boxes" => "box",
        "vertices" => "vertex",
        "optimise" | "optimisation" | "optimization" => "optimize",
        "modeling" => "modelling",
        "colour" | "colours" | "colors" => "color",
        "molding" => "moulding",
        "center" => "centre",
        "cutting" => "cut",
        "bending" => "bend",
        "exporting" => "export",
        "importing" => "import",
        "slicing" => "slice",
        "sizing" => "size",
        "checking" => "check",
        "removing" | "removal" => "remove",
        "distance" | "spacing" => "gap",
        "reassembly" => "reassemble",
        "dimensional" | "dimensioned" => "dimension",
        "accurate" | "accuracy" => "precision",
        "photo" | "photograph" | "picture" => "image",
        "transparency" => "transparent",
        "stp" => "step",
        "igs" => "iges",
        "translation" => "translate",
        _ if word.len() > 3
            && !["ss", "is", "us"]
                .iter()
                .any(|suffix| word.ends_with(suffix)) =>
        {
            word.strip_suffix('s').unwrap_or(word)
        }
        _ => word,
    }
}

pub(super) fn words(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .map(|s| normalize(&s.to_lowercase()).to_owned())
}

// These words can qualify a specific phrase ("remove background", "make
// smaller"), but alone would match large portions of the catalogue.
pub(super) static GENERIC: LazyLock<BTreeSet<String>> = LazyLock::new(|| {
    words(
        "a an the this these that those it my our their his her its i we you me and or if of for to
         is in on at by as are be do does can will could would should please from with without
         how what which when where any there enough between up into out all around about using
         feta tool use want need help get find make generate create show give check calculate tell
         part object model file 3d mm m one two three four new return like just see add",
    )
    .collect()
});

// One ASCII insertion, deletion, substitution or adjacent transposition.
// Only unknown query words are corrected, never names passed to dispatch.
pub(in crate::operations) fn near(a: &[u8], b: &[u8]) -> bool {
    if a.len().abs_diff(b.len()) > 1 {
        return false;
    }
    let (a, b) = if a.len() < b.len() { (b, a) } else { (a, b) };
    let i = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    if a.len() > b.len() {
        return a[i + 1..] == b[i..];
    }
    i == a.len()
        || a[i + 1..] == b[i + 1..]
        || (i + 1 < a.len() && a[i] == b[i + 1] && a[i + 1] == b[i] && a[i + 2..] == b[i + 2..])
}

pub(super) fn terms(query: &str) -> BTreeSet<String> {
    let mut terms = BTreeSet::new();
    for word in words(query) {
        if (6..=40).contains(&word.len())
            && !GENERIC.contains(&word)
            && word.is_ascii()
            && !INDEX.frequency.contains_key(&word)
            && !INDEX.spelling.contains(&word)
        {
            let mut candidates = INDEX
                .spelling
                .iter()
                .filter(|v| near(word.as_bytes(), v.as_bytes()));
            if let (Some(corrected), None) = (candidates.next(), candidates.next()) {
                terms.insert(normalize(corrected).to_owned());
                continue;
            }
        }
        terms.insert(word);
    }
    terms
}
