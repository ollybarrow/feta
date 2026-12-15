//! Minimal bounded parser for KiCad's nested lists. No file references or evaluation.
use super::Result;

pub(super) enum Node {
    Atom(String),
    List(Vec<Node>),
}

impl Node {
    pub fn list(&self) -> &[Self] {
        match self {
            Self::List(v) => v,
            _ => &[],
        }
    }
    pub fn atom(&self) -> Result<&str> {
        match self {
            Self::Atom(v) => Ok(v),
            _ => Err("expected a KiCad atom".into()),
        }
    }
    pub fn get(&self, i: usize) -> Result<&str> {
        self.list()
            .get(i)
            .ok_or_else(|| format!("missing KiCad value in {}", self.tag()))?
            .atom()
    }
    pub fn tag(&self) -> &str {
        self.list()
            .first()
            .and_then(|n| n.atom().ok())
            .unwrap_or("")
    }
    pub fn many<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Self> {
        self.list().iter().filter(move |n| n.tag() == name)
    }
    pub fn find(&self, name: &str) -> Result<Option<&Self>> {
        let mut found = None;
        for n in self.list().iter().filter(|n| n.tag() == name) {
            if found.replace(n).is_some() {
                return Err(format!("duplicate KiCad {name} field"));
            }
        }
        Ok(found)
    }
    pub fn need(&self, name: &str) -> Result<&Self> {
        self.find(name)?
            .ok_or_else(|| format!("missing KiCad {name} in {}", self.tag()))
    }
    pub fn number(&self, i: usize) -> Result<f64> {
        self.get(i)?
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite() && v.abs() <= 1_000_000.)
            .ok_or_else(|| format!("invalid KiCad number in {}", self.tag()))
    }
    pub fn xy(&self) -> Result<[f64; 2]> {
        Ok([self.number(1)?, self.number(2)?])
    }
    pub fn angle(&self) -> Result<f64> {
        if self.list().len() == 3 {
            Ok(0.)
        } else {
            self.number(3)
        }
    }
}

struct Reader<'a> {
    chars: std::iter::Peekable<std::str::Chars<'a>>,
    nodes: usize,
}

impl Reader<'_> {
    fn space(&mut self) {
        while self.chars.peek().is_some_and(char::is_ascii_whitespace) {
            self.chars.next();
        }
    }
    fn read(&mut self, depth: usize) -> Result<Node> {
        self.space();
        self.nodes += 1;
        if self.nodes > 600_000 || depth > 64 {
            return Err("KiCad syntax exceeds 600000 nodes or 64 levels".into());
        }
        let first = self.chars.next().ok_or("unexpected end of KiCad board")?;
        match first {
            '(' => {
                let mut items = Vec::new();
                loop {
                    self.space();
                    if self.chars.peek() == Some(&')') {
                        self.chars.next();
                        return Ok(Node::List(items));
                    }
                    items.push(self.read(depth + 1)?);
                }
            }
            ')' => Err("unmatched closing parenthesis in KiCad board".into()),
            '"' => {
                let mut value = String::new();
                loop {
                    match self.chars.next().ok_or("unterminated KiCad string")? {
                        '"' => break,
                        '\\' => value.push(match self.chars.next() {
                            Some('n') => '\n',
                            Some('t') => '\t',
                            Some('r') => '\r',
                            Some(c @ ('"' | '\\')) => c,
                            _ => return Err("unsupported escape in KiCad string".into()),
                        }),
                        c => value.push(c),
                    }
                }
                Ok(Node::Atom(value))
            }
            _ => {
                let mut value = first.to_string();
                while let Some(&c) = self.chars.peek() {
                    if c.is_ascii_whitespace() || matches!(c, '(' | ')') {
                        break;
                    }
                    if c == '"' {
                        return Err("unexpected quote in KiCad atom".into());
                    }
                    value.push(c);
                    self.chars.next();
                }
                Ok(Node::Atom(value))
            }
        }
    }
}

pub(super) fn parse(input: &[u8]) -> Result<Node> {
    if input.len() > 8 << 20 || input.contains(&0) {
        return Err("expected KiCad board text up to 8 MiB".into());
    }
    let text = std::str::from_utf8(input).map_err(|_| "invalid UTF-8 KiCad board")?;
    let mut reader = Reader {
        chars: text.trim_start_matches('\u{feff}').chars().peekable(),
        nodes: 0,
    };
    let board = reader.read(0)?;
    reader.space();
    if reader.chars.next().is_some() || board.tag() != "kicad_pcb" {
        return Err("expected one kicad_pcb board".into());
    }
    Ok(board)
}
