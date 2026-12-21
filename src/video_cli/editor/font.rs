//! Ship the same glyph advances and kerning as the encoder for native card widths.
use ab_glyph::{Font, FontRef};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::json;
use std::collections::BTreeMap;

pub(super) fn assets() -> (String, String) {
    let bytes = epaint_default_fonts::UBUNTU_LIGHT;
    let font = FontRef::try_from_slice(bytes).expect("bundled Ubuntu Light");
    let chars: Vec<_> = font.codepoint_ids().collect();
    let mut widths = BTreeMap::new();
    let mut kerning = BTreeMap::new();
    for &(id, ch) in &chars {
        widths.insert(ch, font.h_advance_unscaled(id));
        for &(next, other) in &chars {
            let amount = font.kern_unscaled(id, next);
            if amount != 0. {
                kerning.insert(format!("{ch}{other}"), amount);
            }
        }
    }
    let licence = include_str!("../../../THIRD_PARTY.md")
        .split_once("### Ubuntu Light")
        .and_then(|(_, rest)| rest.split_once("### Text rendering libraries"))
        .expect("bundled font licence")
        .0;
    let metrics = json!({
        "widths":widths,"kern":kerning,"em":font.units_per_em(),
        "height":font.height_unscaled(),"ascent":font.ascent_unscaled(),"licence":licence
    });
    (
        STANDARD.encode(bytes),
        metrics.to_string().replace('<', "\\u003c"),
    )
}
