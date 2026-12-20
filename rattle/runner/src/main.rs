//! Rattle Rust-dialect runner. Only fixed-width scalar data crosses the process boundary.
mod bounds;
mod film;

use std::io::{self, Read, Write};

const LIMIT: usize = 36_004_620; // header, 512 meshes, 3M triples, 128 cuts

struct Input<'a> {
    bytes: &'a [u8],
    offset: usize,
}

impl Input<'_> {
    fn word(&mut self) -> Option<u32> {
        let pos = self.offset;
        if self.bytes.len() - pos < 4 {
            return None;
        }
        self.offset += 4;
        Some(u32::from_le_bytes([
            self.bytes[pos],
            self.bytes[pos + 1],
            self.bytes[pos + 2],
            self.bytes[pos + 3],
        ]))
    }
}

fn evaluate(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut input = Input { bytes, offset: 0 };
    if input.word()? != u32::from_le_bytes(*b"FK01") {
        return None;
    }
    let count = input.word()?;
    if count == 0 || count > 512 {
        return None;
    }
    let mut answer = Vec::new();
    answer.extend_from_slice(b"FR01");
    let mut boxes = Vec::new();
    let mut budget = bounds::Budget::new();
    for _ in 0..count {
        let b = budget.measure(&mut input)?;
        b.write(&mut answer);
        boxes.push(b);
    }
    for i in 0..boxes.len() {
        for j in i + 1..boxes.len() {
            answer.push(boxes[i].relation(&boxes[j]));
        }
    }
    film::frames(&mut input, &mut answer)?;
    if input.offset != bytes.len() {
        return None;
    }
    Some(answer)
}

fn main() {
    let mut bytes = Vec::new();
    let mut input = io::stdin().take((LIMIT + 1) as u64);
    if input.read_to_end(&mut bytes).is_err() || bytes.len() > LIMIT {
        std::process::exit(1);
    }
    match evaluate(&bytes) {
        Some(answer) => {
            let mut out = io::stdout().lock();
            if out.write_all(&answer).is_err() || out.flush().is_err() {
                std::process::exit(1);
            }
        }
        None => std::process::exit(1),
    }
}
