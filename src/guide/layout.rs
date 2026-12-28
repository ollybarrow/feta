//! Shared print and screen measurements in logical pixels.
mod panels;
mod samples;
mod steps;
use super::{
    inventory::Item,
    paper::{self, Page},
    plan::Plan,
    render::{self, Body},
    Color,
};
use feta::model::Mesh;
use std::collections::BTreeMap;

const INK: Color = [36, 45, 53];
const MUTED: Color = [79, 93, 104];
const RULE: Color = [191, 201, 204];
const WHITE: Color = [255; 3];
const VIEW: [f32; 3] = [1., 0.86, 1.5];
const THUMB: [usize; 2] = [144, 90];
const PER_PAGE: usize = 11;

pub(super) struct Sheet {
    pub name: String,
    pub page: Page,
    pub height: usize,
    pub step: Option<usize>,
}

struct Book<'a> {
    plan: &'a Plan,
    items: &'a [Item],
    meshes: BTreeMap<&'a str, (&'a Mesh, &'a Item)>,
    samples: Vec<Option<Vec<u8>>>,
}

pub(super) fn layout(
    plan: &Plan,
    items: &[Item],
    meshes: &[&Mesh],
    draft: Option<usize>,
) -> Result<Vec<Sheet>, String> {
    let mut book = Book {
        plan,
        items,
        meshes: BTreeMap::new(),
        samples: Vec::new(),
    };

    for &mesh in meshes {
        let name = &mesh.name;
        let item = items
            .iter()
            .find(|i| i.members.contains(name))
            .ok_or_else(|| format!("model part missing from CSV: {name}"))?;
        if book.meshes.insert(name, (mesh, item)).is_some() {
            return Err(format!("duplicate model part {name}"));
        }
    }
    book.prepare()?;
    let mut sheets = vec![];
    if draft.is_none() {
        for first in (0..items.len()).step_by(PER_PAGE) {
            sheets.push(book.table(first)?);
        }
    }
    book.steps(draft, &mut sheets)?;
    Ok(sheets)
}

fn fitted(
    page: &mut Page,
    pos: [usize; 2],
    s: &str,
    width: usize,
    max: usize,
    bold: bool,
) -> Result<(), String> {
    let size = (24..=max)
        .rev()
        .find(|&sz| paper::measure(s, sz, bold) <= width)
        .ok_or_else(|| format!("shorten {s:?} to fit the guide"))?;
    page.text(pos, s, size, if bold { INK } else { MUTED }, bold)
}

fn tag(page: &mut Page, x: usize, y: usize, s: &str) -> Result<(), String> {
    let w = paper::measure(s, 32, true);
    page.rect([x, y, 62, 48], 11, INK, Some((WHITE, 2)));
    page.text([x + 31 - w / 2, y + 7], s, 32, WHITE, true)
}

impl Book<'_> {
    fn table(&self, first: usize) -> Result<Sheet, String> {
        let mut page = Page::new();
        page.text([18, 6], &self.plan.title, 48, INK, true)?;
        let label = if first == 0 {
            "Parts and tools"
        } else {
            "Parts and tools (continued)"
        };
        page.text([18, 64], label, 36, MUTED, false)?;
        for (x, s) in [
            (25, "ID"),
            (280, "Item and size"),
            (818, "Count"),
            (984, "Steps"),
        ] {
            page.text([x, 128], s, 30, INK, true)?;
        }
        page.line([18, 166], [1182, 166], INK, 3);
        let mut y = 168;
        for (i, it) in self.items.iter().enumerate().skip(first).take(PER_PAGE) {
            tag(&mut page, 16, y + 38, &it.id)?;
            self.sample(&mut page, i, 100, y + 15)?;
            fitted(&mut page, [280, y + 18], &it.item, 510, 38, true)?;
            fitted(&mut page, [280, y + 65], &it.detail, 510, 32, false)?;
            page.text([820, y + 38], &format!("{}×", it.quantity), 37, INK, true)?;
            let usage = it.usage();
            let lines = panels::wrap(&usage, 197, 29, 3)?;
            let top = y + (123 - lines.len() * 31) / 2;
            for (j, line) in lines.iter().enumerate() {
                page.text([984, top + j * 31], line, 29, MUTED, false)?;
            }
            y += 123;
            page.line([18, y], [1182, y], RULE, 2);
        }
        let name = filename("parts", first / PER_PAGE);
        Ok(Sheet {
            name,
            page,
            height: y + 18,
            step: None,
        })
    }
}

fn filename(base: &str, page: usize) -> String {
    if page == 0 {
        format!("{base}.png")
    } else {
        format!("{base}-{}.png", page + 1)
    }
}
