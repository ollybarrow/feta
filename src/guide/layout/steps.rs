use super::*;
use crate::guide::plan::Step;

struct Row {
    first: usize,
    count: usize,
}

fn rows(step: &Step) -> Vec<Row> {
    let mut out = vec![];
    let mut first = 0;
    while first < step.panels.len() {
        let pair = !step.panels[first].wide && step.panels.get(first + 1).is_some_and(|p| !p.wide);
        let count = if pair { 2 } else { 1 };
        out.push(Row { first, count });
        first += count;
    }
    out
}

impl Book<'_> {
    fn header(&self, page: &mut Page, n: usize, continued: bool) -> Result<usize, String> {
        let step = &self.plan.steps[n - 1];
        page.text([18, 4], &n.to_string(), 106, INK, true)?;
        page.text([164, 14], &step.title, 54, INK, true)?;
        let mut y = 84;
        if continued {
            page.text([164, 76], "Continued", 32, MUTED, false)?;
            y = 128;
        } else {
            let mut strip = Vec::new();
            for (i, it) in self.items.iter().enumerate() {
                let count = step
                    .panels
                    .iter()
                    .flat_map(|p| &p.install)
                    .filter(|m| it.members.contains(*m))
                    .count();
                if count > 0 {
                    strip.push((i, count));
                }
            }
            for name in &step.tools {
                let i = self.items.iter().position(|it| &it.item == name).unwrap();
                strip.push((i, self.items[i].quantity));
            }
            for chunk in strip.chunks(6) {
                page.rect([164, y, 1018, 168], 16, WHITE, Some((RULE, 2)));
                for (k, &(i, count)) in chunk.iter().enumerate() {
                    let x = 176 + k * 166;
                    let it = &self.items[i];
                    if it.tool() && (k == 0 || !self.items[chunk[k - 1].0].tool()) {
                        page.line([x - 8, y + 12], [x - 8, y + 154], MUTED, 3);
                    }
                    self.sample(page, i, x, y + 6)?;
                    page.text([x + 4, y + 111], &format!("{count}×"), 32, INK, true)?;
                    tag(page, x + 78, y + 104, &it.id)?;
                }
                y += 180;
            }
        }
        if let Some(w) = &step.warning {
            page.rect([18, y, 1164, 58], 10, [255, 240, 221], None);
            page.text([36, y + 10], w, 34, [125, 59, 25], true)?;
            y += 70;
        }
        Ok(y + 6)
    }

    fn sheets(&self, n: usize) -> Result<Vec<Sheet>, String> {
        let step = &self.plan.steps[n - 1];
        let mut sheets = vec![];
        for (i, chunk) in rows(step).chunks(2).enumerate() {
            let mut page = Page::new();
            let mut y = self.header(&mut page, n, i > 0)?;
            let h = ((1580 - y) / chunk.len() - 18).min(1040);
            for row in chunk {
                let w = if row.count == 2 { 573 } else { 1164 };
                for k in 0..row.count {
                    let j = row.first + k;
                    self.panel(&mut page, [18 + k * 591, y, w, h], n, j)
                        .map_err(|e| format!("step {n}, panel {}: {e}", j + 1))?;
                }
                y += h + 18;
            }
            sheets.push(Sheet {
                name: filename(&format!("step-{n:02}"), i),
                page,
                height: y,
                step: Some(n),
            });
        }
        Ok(sheets)
    }

    pub(super) fn steps(
        &self,
        draft: Option<usize>,
        sheets: &mut Vec<Sheet>,
    ) -> Result<(), String> {
        let numbers: Vec<_> = (1..=self.plan.steps.len())
            .filter(|&n| draft.is_none_or(|i| n == i))
            .collect();
        let total: usize = numbers
            .iter()
            .map(|&n| rows(&self.plan.steps[n - 1]).len().div_ceil(2))
            .sum();
        if sheets.len() + total > 64 {
            return Err("split guides over 64 pages".into());
        }
        for chunk in numbers.chunks(4) {
            std::thread::scope(|scope| -> Result<(), String> {
                let jobs: Vec<_> = chunk
                    .iter()
                    .map(|&n| scope.spawn(move || self.sheets(n)))
                    .collect();
                for job in jobs {
                    sheets.extend(job.join().map_err(|_| "guide worker failed")??);
                }
                Ok(())
            })?;
        }
        Ok(())
    }
}
