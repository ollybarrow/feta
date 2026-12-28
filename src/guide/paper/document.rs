//! A4 portrait with 12mm side margins and a 327 dpi print canvas.
use super::{measure, Canvas, Label, Mark, Page, HEIGHT, PRINT_HEIGHT, WIDTH};
use flate2::{write::ZlibEncoder, Compression};
use std::{fmt::Write as _, io::Write as _};

const FOOTER: [u8; 3] = [65, 72, 80];
const SCALE: f32 = 0.44;
const LEFT: f32 = 33.5;
const BOTTOM: f32 = 60.2;

struct Pdf {
    bytes: Vec<u8>,
    offsets: Vec<usize>,
}

impl Pdf {
    fn object(&mut self, dictionary: &str, stream: Option<&[u8]>) {
        self.offsets.push(self.bytes.len());
        writeln!(self.bytes, "{} 0 obj\n<< {dictionary}", self.offsets.len()).unwrap();
        if let Some(data) = stream {
            writeln!(self.bytes, "/Length {} >>\nstream", data.len()).unwrap();
            self.bytes.extend(data);
            self.bytes.extend(b"\nendstream\n");
        } else {
            self.bytes.extend(b">>\n");
        }
        self.bytes.extend(b"endobj\n");
    }

    fn finish(mut self) -> Vec<u8> {
        let pos = self.bytes.len();
        let count = self.offsets.len() + 1;
        writeln!(self.bytes, "xref\n0 {count}\n0000000000 65535 f ").unwrap();
        for offset in self.offsets {
            writeln!(self.bytes, "{offset:010} 00000 n ").unwrap();
        }
        writeln!(
            self.bytes,
            "trailer\n<< /Size {count} /Root 1 0 R >>\nstartxref\n{pos}\n%%EOF"
        )
        .unwrap();
        self.bytes
    }
}

// Supply the exact UTF-16 text for copy/search. The invisible fixed-pitch
// fallback is fit to the label extent so search matches highlight the words.
fn searchable(commands: &mut String, label: &Label) {
    if label.text.is_empty() {
        return;
    }
    let x = LEFT + label.pos[0] as f32 * SCALE;
    let y = BOTTOM + ((PRINT_HEIGHT - label.pos[1]) as f32 - label.ascent) * SCALE;
    let w = SCALE * label.width / (0.6 * label.text.chars().count() as f32);
    let h = SCALE * label.size as f32;
    commands.push_str("/Span << /ActualText <FEFF");
    for unit in label.text.encode_utf16() {
        write!(commands, "{unit:04X}").unwrap();
    }
    write!(
        commands,
        "> >> BDC\nBT /F1 1 Tf 3 Tr {w:.3} 0 0 {h:.3} {x:.2} {y:.2} Tm <"
    )
    .unwrap();
    for c in label.text.chars() {
        write!(commands, "{:02X}", u8::try_from(c).unwrap_or(b'?')).unwrap();
    }
    commands.push_str("> Tj ET\nEMC\n");
}

fn paint(page: &Page, title: &str, number: &str) -> Result<(Vec<u8>, String), String> {
    let mut canvas = Canvas::new(PRINT_HEIGHT, 2);
    page.paint(&mut canvas)?;
    let mut commands = format!(
        "q {} 0 0 {} {LEFT} {BOTTOM} cm /I Do Q\n",
        WIDTH as f32 * SCALE,
        PRINT_HEIGHT as f32 * SCALE
    );
    for mark in &page.marks {
        if let Mark::Text(label) = mark {
            searchable(&mut commands, label);
        }
    }
    let right = WIDTH - measure(number, 24, false);
    let size = (14..=24)
        .rev()
        .find(|s| measure(title, *s, false) + 36 <= right)
        .ok_or("guide title too long for the PDF footer")?;
    for label in [
        Label::new([0, HEIGHT + 24], title, size, FOOTER, false)?,
        Label::new([right, HEIGHT + 24], number, 24, FOOTER, false)?,
    ] {
        label.draw(&mut canvas);
        searchable(&mut commands, &label);
    }
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
    encoder.write_all(&canvas.rgb).map_err(|e| e.to_string())?;
    Ok((encoder.finish().map_err(|e| e.to_string())?, commands))
}

pub(super) fn write(pages: &[Page], title: &str) -> Result<Vec<u8>, String> {
    if pages.is_empty() {
        return Err("cannot print an empty guide".into());
    }
    let mut pdf = Pdf {
        bytes: b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n".to_vec(),
        offsets: Vec::new(),
    };
    let n = pages.len();
    let mut kids = String::new();
    for i in 0..n {
        write!(kids, "{} 0 R ", 4 + 3 * i).unwrap();
    }
    pdf.object("/Type /Catalog /Pages 2 0 R", None);
    pdf.object(&format!("/Type /Pages /Count {n} /Kids [{kids}]"), None);
    pdf.object(
        "/Type /Font /Subtype /Type1 /BaseFont /Courier /Encoding /WinAnsiEncoding",
        None,
    );
    for (i, page) in pages.iter().enumerate() {
        let (rgb, commands) = paint(page, title, &format!("{} / {n}", i + 1))?;
        let image = 5 + 3 * i;
        pdf.object(
            &format!(
                "/Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Contents {} 0 R
                /Resources << /XObject << /I {image} 0 R >> /Font << /F1 3 0 R >> >>",
                image + 1
            ),
            None,
        );
        pdf.object(
            &format!(
                "/Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceRGB
                /BitsPerComponent 8 /Filter /FlateDecode",
                WIDTH * 2,
                PRINT_HEIGHT * 2
            ),
            Some(&rgb),
        );
        pdf.object("", Some(commands.as_bytes()));
    }
    Ok(pdf.finish())
}
