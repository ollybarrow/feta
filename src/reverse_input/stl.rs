use super::{
    mesh::{Builder, Corner},
    position, triple,
};
use feta::model::Mesh;

pub(super) fn parse(bytes: &[u8]) -> Result<Vec<Mesh>, String> {
    // A binary header is arbitrary and can begin with the word "solid".
    // An exact count and byte length distinguish it from the ASCII spelling.
    if let Some(header) = bytes.get(..84) {
        let count = u32::from_le_bytes(header[80..].try_into().unwrap());
        if 84 + 50 * u64::from(count) == bytes.len() as u64 {
            return binary(bytes);
        }
    }
    let text =
        std::str::from_utf8(bytes).map_err(|_| "invalid binary STL triangle count or length")?;
    ascii(text.trim_start_matches('\u{feff}'))
}

fn binary(bytes: &[u8]) -> Result<Vec<Mesh>, String> {
    if bytes[..80]
        .windows(6)
        .any(|w| w.eq_ignore_ascii_case(b"COLOR="))
    {
        return Err("colored binary STL is unsupported, use GLB".into());
    }
    let mut out = Builder::default();
    for tri in bytes[84..].chunks_exact(50) {
        if tri[48..] != [0, 0] {
            return Err("binary STL face attributes or colors are unsupported, use GLB".into());
        }
        let mut corners = [Corner::plain([0.; 3]); 3];
        for (row, corner) in tri[12..48].chunks_exact(12).zip(&mut corners) {
            let coords = std::array::from_fn(|j| {
                f32::from_le_bytes(row[j * 4..j * 4 + 4].try_into().unwrap()) as f64
            });
            corner.p = position(coords, 0.001)?;
        }
        // Recalculate face normals from winding. STL writers often store zeros.
        out.triangle(corners, 0)?;
    }
    out.finish()
}

fn ascii(text: &str) -> Result<Vec<Mesh>, String> {
    let mut out = Builder::default();
    let mut lines = text.lines().map(str::trim).filter(|s| !s.is_empty());
    let mut solids = 0;
    while let Some(header) = lines.next() {
        let mut fields = header.split_whitespace();
        if fields.next() != Some("solid") {
            return Err("expected ASCII STL solid or a valid binary length".into());
        }
        out.start(header["solid".len()..].trim())?;
        solids += 1;
        loop {
            let mut f = lines
                .next()
                .ok_or("missing STL endsolid")?
                .split_whitespace();
            match f.next() {
                Some("endsolid") => break,
                Some("facet") if f.next() == Some("normal") => {
                    triple(f)?;
                }
                _ => return Err("expected STL facet normal or endsolid".into()),
            }
            expect(&mut lines, &["outer", "loop"])?;
            let mut corners = [Corner::plain([0.; 3]); 3];
            for c in &mut corners {
                let mut f = lines.next().ok_or("missing STL vertex")?.split_whitespace();
                if f.next() != Some("vertex") {
                    return Err("expected STL vertex".into());
                }
                c.p = position(triple(f)?, 0.001)?;
            }
            expect(&mut lines, &["endloop"])?;
            expect(&mut lines, &["endfacet"])?;
            out.triangle(corners, 0)?;
        }
    }
    if solids == 0 {
        return Err("empty STL".into());
    }
    out.finish()
}

fn expect<'a>(lines: &mut impl Iterator<Item = &'a str>, tokens: &[&str]) -> Result<(), String> {
    if !lines
        .next()
        .is_some_and(|s| s.split_whitespace().eq(tokens.iter().copied()))
    {
        return Err(format!("expected STL {}", tokens.join(" ")));
    }
    Ok(())
}
