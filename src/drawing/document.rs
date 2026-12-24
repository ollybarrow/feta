//! Shared vector PDF writer. Each page stream supplies its own drawing transform.
use std::fmt::Write;

pub(super) fn pdf(bounds: &str, font: &str, pages: &[String]) -> Vec<u8> {
    let count = pages.len();
    let numbers = (0..count).map(|i| if i == 0 { 3 } else { 5 + 2 * i });
    let mut kids = String::new();
    for n in numbers.clone() {
        write!(kids, "{n} 0 R ").unwrap();
    }
    let mut out = String::from("%PDF-1.4\n");
    let mut offsets = Vec::new();
    let mut object = |data: &str| {
        offsets.push(out.len());
        writeln!(out, "{} 0 obj\n{data}\nendobj", offsets.len()).unwrap();
    };
    object("<< /Type /Catalog /Pages 2 0 R >>");
    object(&format!(
        "<< /Type /Pages /Count {count} /Kids [{}] >>",
        kids.trim_end()
    ));
    // Retain the original A3 object order and shared font IDs.
    for (n, stream) in numbers.zip(pages) {
        let id = if n == 3 { 6 } else { n + 1 };
        object(&format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {bounds}] /Resources << /Font << /F1 4 0 R /F2 5 0 R >> >> /Contents {id} 0 R >>"));
        if n == 3 {
            for suffix in ["", "-Bold"] {
                object(&format!(
                    "<< /Type /Font /Subtype /Type1 /BaseFont /{font}{suffix} >>"
                ));
            }
        }
        object(&format!(
            "<< /Length {} >>\nstream\n{stream}endstream",
            stream.len()
        ));
    }
    let xref = out.len();
    let size = offsets.len() + 1;
    writeln!(out, "xref\n0 {size}\n0000000000 65535 f ").unwrap();
    for offset in offsets {
        writeln!(out, "{offset:010} 00000 n ").unwrap();
    }
    writeln!(
        out,
        "trailer\n<< /Size {size} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF"
    )
    .unwrap();
    out.into_bytes()
}
