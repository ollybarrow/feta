use super::{
    plan::{self, Plan},
    Color,
};
use serde::Serialize;
use std::collections::BTreeSet;

const PALETTE: [Color; 8] = [
    [117, 167, 166],
    [232, 171, 116],
    [161, 176, 207],
    [208, 125, 107],
    [176, 191, 142],
    [224, 195, 128],
    [157, 150, 175],
    [138, 173, 201],
];

#[derive(Serialize)]
pub(super) struct Item {
    pub id: String,
    pub item: String,
    pub quantity: usize,
    pub detail: String,
    pub kind: String,
    pub members: Vec<String>,
    pub color: Color,
    pub steps: Vec<usize>,
}
impl Item {
    pub fn tool(&self) -> bool {
        self.kind == "tool"
    }
    pub fn usage(&self) -> String {
        self.steps
            .iter()
            .map(usize::to_string)
            .collect::<Vec<_>>()
            .join(", ")
    }
}

fn letters(mut index: usize) -> String {
    let mut out = String::new();
    loop {
        out.insert(0, (b'A' + (index % 26) as u8) as char);
        if index < 26 {
            return out;
        }
        index = index / 26 - 1;
    }
}

pub(super) fn read(plan: &Plan, bytes: &[u8]) -> Result<Vec<Item>, String> {
    let mut csv = csv::ReaderBuilder::new()
        .trim(csv::Trim::All)
        .from_reader(bytes);
    let headers = csv.headers().map_err(|e| e.to_string())?.clone();
    if headers.iter().collect::<BTreeSet<_>>().len() != headers.len() {
        return Err("duplicate CSV headings".into());
    }
    let col = |key: &str| {
        headers
            .iter()
            .position(|h| h == key)
            .ok_or_else(|| format!("missing CSV column {key:?}"))
    };
    let name = col(plan.item_column.as_deref().unwrap_or("item"))?;
    let qty = col(plan.quantity_column.as_deref().unwrap_or("quantity"))?;
    let mut taken = BTreeSet::new();
    let mut items = Vec::new();
    let mut names = BTreeSet::new();
    for (index, row) in csv.records().enumerate() {
        let row = row.map_err(|e| e.to_string())?;
        let field = |key| col(key).ok().and_then(|i| row.get(i)).unwrap_or("");
        let item = &row[name];
        plan::label(item)?;
        if !names.insert(item.to_owned()) {
            return Err(format!("duplicate item: {item}"));
        }
        let quantity = row[qty]
            .parse::<usize>()
            .ok()
            .filter(|n| (1..=999).contains(n))
            .ok_or_else(|| format!("{item}: expected quantity 1..999"))?;
        let detail = field("detail");
        if !detail.is_empty() {
            plan::label(detail)?;
        }
        let kind = match field("kind") {
            "" | "part" => "part",
            k @ ("screw" | "tool") => k,
            other => return Err(format!("{item}: unknown kind {other:?}")),
        };
        let members = match (plan.members.get(item), field("members")) {
            (Some(v), "") => v.clone(),
            (Some(_), _) => return Err(format!("{item}: supply members only once")),
            (None, "") if kind == "tool" => vec![],
            (None, "") => vec![item.to_owned()],
            (None, s) => s.split('|').map(|m| m.trim().to_owned()).collect(),
        };
        if (kind != "tool" && members.len() != quantity) || (kind == "tool" && members.len() > 1) {
            return Err(format!(
                "{item}: quantity {quantity} needs one member per part, or one sample per tool"
            ));
        }
        for m in &members {
            plan::label(m)?;
            if !taken.insert(m.clone()) {
                return Err(format!("duplicate member {m:?}"));
            }
        }
        let color = match plan.colors.get(item) {
            Some(s) => plan::color(s)?,
            None => PALETTE[index % PALETTE.len()],
        };
        if kind == "screw"
            && items
                .iter()
                .any(|i: &Item| i.kind == "screw" && i.color == color)
        {
            return Err(format!("give {item} a distinct screw colour"));
        }
        items.push(Item {
            id: letters(index),
            item: item.into(),
            quantity,
            detail: detail.into(),
            kind: kind.into(),
            members,
            color,
            steps: vec![],
        });
    }
    if !(1..=256).contains(&items.len()) {
        return Err("expected 1..256 parts list entries".into());
    }
    for k in plan.members.keys().chain(plan.colors.keys()) {
        if !names.contains(k) {
            return Err(format!("unknown item {k:?} in guide plan"));
        }
    }
    Ok(items)
}

#[test]
fn letters_continue_after_z() {
    assert_eq!(
        [0, 25, 26, 27, 51, 52].map(letters),
        ["A", "Z", "AA", "AB", "AZ", "BA"]
    );
}
