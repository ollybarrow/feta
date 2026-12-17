use super::{Part, TIMKEN};
use serde_json::json;

pub(super) fn populate(mut add: impl FnMut(Part)) {
    // Nominal boundary dimensions d × D × B in mm. Timken catalogue 10857,
    // printed pages 21 and 29. Only the specified base numbers are indexed.
    for (code, bore, outside, width) in [
        (603, 3, 9, 3),
        (604, 4, 12, 4),
        (605, 5, 14, 5),
        (606, 6, 17, 6),
        (607, 7, 19, 6),
        (608, 8, 22, 7),
        (6000, 10, 26, 8),
        (6200, 10, 30, 9),
        (6300, 10, 35, 11),
        (6001, 12, 28, 8),
        (6201, 12, 32, 10),
        (6301, 12, 37, 12),
        (6002, 15, 32, 9),
        (6202, 15, 35, 11),
        (6302, 15, 42, 13),
        (6003, 17, 35, 10),
        (6203, 17, 40, 12),
        (6303, 17, 47, 14),
        (6004, 20, 42, 12),
        (6204, 20, 47, 14),
        (6304, 20, 52, 15),
        (6005, 25, 47, 12),
        (6205, 25, 52, 15),
        (6305, 25, 62, 17),
        (6006, 30, 55, 13),
        (6206, 30, 62, 16),
        (6306, 30, 72, 19),
    ] {
        let mut p = Part::new(
            format!("timken:{code}"),
            "bearing",
            "Timken",
            &code.to_string(),
            TIMKEN,
            json!({"bore":bore,"outside":outside,"width":width}),
        );
        p.keywords.push_str(" deep groove ball");
        add(p);
    }

    // Side is the maximum square frame dimension from the mechanical drawing.
    for (sku, part, frame, side, length, shaft, projection, pitch) in [
        (1200, "SY42STH47-1206A", 17, 42.3, 48, 5, 24, 31),
        (1204, "SY20STH30-0604A", 8, 20.2, 30, 4, 15, 16),
        (1205, "SY28STH32-0674A", 11, 28.2, 32, 5, 20, 23),
        (2267, "SY42STH38-1684A", 17, 42.3, 38, 5, 24, 31),
    ] {
        let mut p = Part::new(
            format!("pololu:{sku}"),
            "motor",
            "Pololu",
            part,
            &format!("https://www.pololu.com/product/{sku}"),
            json!({"side":side,"length":length,"shaft":shaft,"projection":projection,"mountPitch":pitch}),
        );
        p.keywords
            .push_str(&format!(" stepper nema {frame} nema{frame}"));
        add(p);
    }
}
