use super::page::{Ink, Page};
use std::fmt::Write;

impl Ink {
    fn style(self) -> (&'static str, f64, &'static str) {
        match self {
            Self::Geometry => ("#162e45", 0.35, "GEOMETRY"),
            Self::Dimension => ("#006f78", 0.22, "DIMENSIONS"),
            Self::Guide => ("#9aabba", 0.16, "FRAME"),
            Self::Title => ("#162e45", 0.35, "LABELS"),
        }
    }
}

pub(super) fn svg(page: &Page) -> Vec<u8> {
    let mut s = String::from(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="420mm" height="297mm" viewBox="0 0 420 297" font-family="Liberation Mono,monospace">
<rect width="420" height="297" fill="white"/>
<g fill="none" stroke-linecap="round" transform="translate(0 297) scale(1 -1)">
"#,
    );
    for line in page.lines.chunk_by(|a, b| a.1.style() == b.1.style()) {
        let (color, width, _) = line[0].1.style();
        write!(s, "<path stroke=\"{color}\" stroke-width=\"{width}\" d=\"").unwrap();
        for ([[x, y], [u, v]], _) in line {
            write!(s, "M{x:.4} {y:.4}L{u:.4} {v:.4}").unwrap();
        }
        s.push_str("\"/>\n");
    }
    s.push_str("</g>\n");
    // Labels are generated from numbers and fixed ASCII captions only.
    for label in &page.labels {
        let [x, y] = label.at;
        let color = label.ink.style().0;
        let weight = if matches!(label.ink, Ink::Title) {
            700
        } else {
            400
        };
        writeln!(s,"<text x=\"{x:.4}\" y=\"{:.4}\" font-size=\"{}\" font-weight=\"{weight}\" fill=\"{color}\">{}</text>",297.-y,label.size,label.text).unwrap();
    }
    s.push_str("</svg>\n");
    s.into_bytes()
}

fn pdf_color(ink: Ink) -> &'static str {
    match ink {
        Ink::Geometry | Ink::Title => "0.086 0.18 0.271",
        Ink::Dimension => "0 0.435 0.471",
        Ink::Guide => "0.604 0.671 0.729",
    }
}

// One uncompressed vector page, using the built-in Courier fonts. The
// content stream works in millimetres and the MediaBox in PostScript points.
pub(super) fn pdf(page: &Page) -> Vec<u8> {
    let mut stream = String::from("2.83464567 0 0 2.83464567 0 0 cm\n1 J\n");
    for line in page.lines.chunk_by(|a, b| a.1.style() == b.1.style()) {
        let ink = line[0].1;
        writeln!(stream, "{} RG {} w", pdf_color(ink), ink.style().1).unwrap();
        for chunk in line.chunks(512) {
            for ([[x, y], [u, v]], _) in chunk {
                writeln!(stream, "{x:.4} {y:.4} m {u:.4} {v:.4} l").unwrap();
            }
            stream.push_str("S\n");
        }
    }
    for label in &page.labels {
        let [x, y] = label.at;
        let font = if matches!(label.ink, Ink::Title) {
            "F2"
        } else {
            "F1"
        };
        writeln!(
            stream,
            "BT /{font} {} Tf {} rg {x:.4} {y:.4} Td ({}) Tj ET",
            label.size,
            pdf_color(label.ink),
            label.text
        )
        .unwrap();
    }
    let mut out = String::from("%PDF-1.4\n");
    let mut offsets = Vec::new();
    for obj in [
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Count 1 /Kids [3 0 R] >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 1190.55118 841.88976] /Resources << /Font << /F1 4 0 R /F2 5 0 R >> >> /Contents 6 0 R >>",
        "<< /Type /Font /Subtype /Type1 /BaseFont /Courier >>",
        "<< /Type /Font /Subtype /Type1 /BaseFont /Courier-Bold >>",
    ] {
        offsets.push(out.len());
        writeln!(out,"{} 0 obj\n{obj}\nendobj",offsets.len()).unwrap();
    }
    offsets.push(out.len());
    writeln!(
        out,
        "6 0 obj\n<< /Length {} >>\nstream\n{stream}endstream\nendobj",
        stream.len()
    )
    .unwrap();
    let xref = out.len();
    out.push_str("xref\n0 7\n0000000000 65535 f \n");
    for offset in offsets {
        writeln!(out, "{offset:010} 00000 n ").unwrap();
    }
    writeln!(
        out,
        "trailer\n<< /Size 7 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF"
    )
    .unwrap();
    out.into_bytes()
}

// DXF R2000. Single views never include rulers, labels or a page frame.
pub(super) fn dxf(page: &Page) -> Vec<u8> {
    let mut s=String::from("0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1015\n9\n$INSUNITS\n70\n4\n9\n$MEASUREMENT\n70\n1\n0\nENDSEC\n");
    s.push_str("0\nSECTION\n2\nTABLES\n0\nTABLE\n2\nLAYER\n5\n1\n100\nAcDbSymbolTable\n70\n5\n");
    for (i, (name, color)) in [
        ("0", 7),
        ("GEOMETRY", 7),
        ("DIMENSIONS", 4),
        ("LABELS", 7),
        ("FRAME", 8),
    ]
    .into_iter()
    .enumerate()
    {
        writeln!(s,"0\nLAYER\n5\n{}\n100\nAcDbSymbolTableRecord\n100\nAcDbLayerTableRecord\n2\n{name}\n70\n0\n62\n{color}\n6\nCONTINUOUS",i+2).unwrap();
    }
    s.push_str("0\nENDTAB\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n");
    let mut id = 0x100;
    for ([[x, y], [u, v]], ink) in &page.lines {
        let layer = ink.style().2;
        writeln!(s,"0\nLINE\n5\n{id:X}\n100\nAcDbEntity\n8\n{layer}\n100\nAcDbLine\n10\n{x}\n20\n{y}\n30\n0\n11\n{u}\n21\n{v}\n31\n0").unwrap();
        id += 1;
    }
    for label in &page.labels {
        let [x, y] = label.at;
        let layer = label.ink.style().2;
        writeln!(s,"0\nTEXT\n5\n{id:X}\n100\nAcDbEntity\n8\n{layer}\n100\nAcDbText\n10\n{x}\n20\n{y}\n30\n0\n40\n{}\n1\n{}\n100\nAcDbText",label.size*0.7,label.text).unwrap();
        id += 1;
    }
    s.push_str("0\nENDSEC\n0\nEOF\n");
    s.into_bytes()
}
