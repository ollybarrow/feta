//! Compact and spaced numeric G-code, plus PrusaSlicer and Cura annotations.
use std::str::FromStr;

fn number(line: &mut &str) -> Result<f64, String> {
    let before = *line;
    let rest = line.strip_prefix(['-', '+']).unwrap_or(line);
    let rest = rest.trim_start_matches(|c: char| c.is_ascii_digit());
    *line = rest.strip_prefix('.').map_or(rest, |tail| {
        tail.trim_start_matches(|c: char| c.is_ascii_digit())
    });
    let s = &before[..before.len() - line.len()];
    let n = f64::from_str(s).map_err(|_| "missing or invalid numeric word")?;
    if n.is_finite() && n.abs() <= 1e12 {
        Ok(n)
    } else {
        Err("numeric word out of range".into())
    }
}

pub(super) fn command(line: &mut &str) -> Result<String, String> {
    if line.starts_with(['N', 'n']) && line.as_bytes().get(1).is_some_and(u8::is_ascii_digit) {
        *line = line[1..]
            .trim_start_matches(|c: char| c.is_ascii_digit())
            .trim_start();
    }
    let code = line
        .as_bytes()
        .first()
        .copied()
        .ok_or("missing command")?
        .to_ascii_uppercase();
    if !matches!(code, b'G' | b'M' | b'T')
        || !line.as_bytes().get(1).is_some_and(u8::is_ascii_digit)
    {
        return Ok("macro".into());
    }
    *line = &line[1..];
    let n = number(line)?;
    Ok(format!("{}{n}", code as char))
}

#[derive(Default)]
pub(super) struct Words([Option<f64>; 26]);

impl Words {
    pub fn parse(mut line: &str, homing: bool) -> Result<Self, String> {
        let mut values = Self::default();
        while !line.trim_start().is_empty() {
            line = line.trim_start();
            if line.starts_with('(') {
                line = line.split_once(')').ok_or("unterminated G-code comment")?.1;
                continue;
            }
            let c = line.as_bytes()[0].to_ascii_uppercase();
            if !c.is_ascii_uppercase() {
                return Err("expected a numeric G-code word".into());
            }
            line = line[1..].trim_start();
            let val = if homing
                && b"XYZOWHLRS".contains(&c)
                && line.as_bytes().first().is_none_or(u8::is_ascii_alphabetic)
            {
                0.
            } else {
                number(&mut line)?
            };
            if values.0[(c - b'A') as usize].replace(val).is_some() {
                return Err(format!("repeated {} word", c as char));
            }
        }
        Ok(values)
    }

    pub fn get(&self, c: u8) -> Option<f64> {
        self.0[(c - b'A') as usize]
    }

    pub fn extra_axes(&self) -> bool {
        self.0
            .iter()
            .enumerate()
            .any(|(i, v)| v.is_some() && !b"XYZEF".contains(&(b'A' + i as u8)))
    }
}

pub(super) fn role(text: &str) -> u8 {
    let s = text.to_ascii_lowercase();
    if s.contains("support") {
        4
    } else if s.contains("skirt") || s.contains("brim") || s.contains("raft") {
        5
    } else if s.contains("perimeter") || s.contains("wall") {
        1
    } else if s.contains("skin")
        || s.contains("solid")
        || s.contains("top surface")
        || s.contains("bottom surface")
    {
        3
    } else if s.contains("fill") {
        2
    } else {
        6
    }
}

pub(super) fn seconds(text: &str) -> Option<f64> {
    let mut seconds = 0.;
    let mut rest = text.trim();
    if rest.is_empty() {
        return None;
    }
    while !rest.is_empty() {
        let n = number(&mut rest).ok()?;
        if n < 0. {
            return None;
        }
        rest = rest.trim_start();
        let scale = match rest.as_bytes().first() {
            Some(b'd') => 86400.,
            Some(b'h') => 3600.,
            Some(b'm') => 60.,
            Some(b's') => 1.,
            None => return Some(seconds + n),
            _ => return None,
        };
        seconds += n * scale;
        rest = rest[1..].trim_start();
    }
    Some(seconds)
}
