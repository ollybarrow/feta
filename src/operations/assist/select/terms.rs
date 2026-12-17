//! Small, explicit vocabulary. Never silently discard an unknown noun.
use crate::model::math::V;
use std::collections::BTreeSet;

pub(super) type Words = BTreeSet<String>;

fn canonical(word: &str) -> &str {
    match word {
        "boxes" => "box",
        "meshes" => "mesh",
        "status" | "chassis" | "axis" | "glass" => word,
        _ if word.len() > 3 => word.strip_suffix('s').unwrap_or(word),
        _ => word,
    }
}

pub(super) fn words(text: &str) -> Words {
    let mut normalized = String::with_capacity(text.len());
    let mut lower = false;
    for c in text.chars() {
        if lower && c.is_uppercase() {
            normalized.push(' ');
        }
        normalized.push(c);
        lower = c.is_lowercase();
    }
    normalized
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .map(|s| {
            let s = s.to_lowercase();
            match canonical(&s) {
                "lcd" | "screen" => "display",
                "key" | "pushbutton" => "button",
                "indicator" | "led" => "status",
                "slider" | "lid" => "cover",
                "bore" | "drill" | "drilling" => "hole",
                "mounting" => "mount",
                "socket" | "plug" => "connector",
                "lead" | "cable" => "wire",
                "pcb" => "board",
                "cuboid" | "block" => "box",
                w => w,
            }
            .to_string()
        })
        .filter(|s| {
            !matches!(
                s.as_str(),
                "the" | "a" | "an" | "find" | "all" | "show" | "select" | "me" | "part" | "to"
            )
        })
        .collect()
}

pub(super) struct Relation<'q> {
    pub phrase: &'static str,
    pub reference: &'q str,
    axis: usize,
    sign: f64,
}

impl Relation<'_> {
    pub fn accepts(&self, p: V, reference: V) -> bool {
        (p[self.axis] - reference[self.axis]) * self.sign > 0.
    }
}

pub(super) fn split(query: &str) -> (&str, Option<Relation<'_>>) {
    for (phrase, axis, sign) in [
        ("behind", 2, -1.),
        ("in front of", 2, 1.),
        ("above", 1, 1.),
        ("below", 1, -1.),
        ("under", 1, -1.),
        ("left of", 0, -1.),
        ("right of", 0, 1.),
    ] {
        let marker = format!(" {phrase} ");
        if let Some((subject, reference)) = query.split_once(marker.as_str()) {
            let reference = reference.strip_prefix("the ").unwrap_or(reference);
            return (
                subject,
                Some(Relation {
                    phrase,
                    reference,
                    axis,
                    sign,
                }),
            );
        }
    }
    (query, None)
}
