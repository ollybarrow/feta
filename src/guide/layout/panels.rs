use super::*;

pub(super) fn wrap(
    s: &str,
    width: usize,
    size: usize,
    limit: usize,
) -> Result<Vec<String>, String> {
    let mut lines = vec![];
    let mut line = String::new();
    for word in s.split_whitespace() {
        if !line.is_empty() && paper::measure(&format!("{line} {word}"), size, false) > width {
            lines.push(std::mem::take(&mut line));
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
        if lines.len() >= limit || paper::measure(&line, size, false) > width {
            return Err(format!("text needs more than {limit} lines, shorten {s:?}"));
        }
    }
    lines.push(line);
    // Keep short phrases together instead of leaving a lone final word.
    if lines.len() == 2 && lines[1].split_whitespace().count() == 1 {
        if let Some((start, tail)) = lines[0].rsplit_once(' ') {
            let end = format!("{tail} {}", lines[1]);
            if paper::measure(&end, size, false) <= width {
                return Ok(vec![start.to_owned(), end]);
            }
        }
    }
    Ok(lines)
}

// Choose nearby white space for a tag without covering another label or the part.
fn spot(
    rgb: &[u8],
    w: usize,
    h: usize,
    [x, y]: [usize; 2],
    taken: &[[usize; 2]],
) -> Result<[usize; 2], String> {
    let mut best = None;
    let mut score = usize::MAX;
    for b in (28..h - 28).step_by(14) {
        for a in (36..w - 36).step_by(14) {
            if (a < 98 && b < 90)
                || taken
                    .iter()
                    .any(|p| p[0].abs_diff(a) < 70 && p[1].abs_diff(b) < 56)
            {
                continue;
            }
            let distance = x.abs_diff(a).pow(2) + y.abs_diff(b).pow(2);
            if distance < 72 * 72 || distance >= score {
                continue;
            }
            let clear = (b - 25..b + 25).step_by(3).all(|j| {
                rgb[(j * w + a - 32) * 3..(j * w + a + 32) * 3]
                    .iter()
                    .all(|&v| v == 255)
            });
            if clear {
                score = distance;
                best = Some([a, b]);
            }
        }
    }
    best.ok_or_else(|| "no space for a part tag, split the panel or change view".into())
}

impl Book<'_> {
    fn bodies(&self, n: usize, j: usize) -> Vec<Body<'_>> {
        let p = &self.plan.steps[n - 1].panels[j];
        self.plan.steps[..n]
            .iter()
            .enumerate()
            .flat_map(|(k, step)| {
                step.panels
                    .iter()
                    .take(if k == n - 1 { j + 1 } else { step.panels.len() })
            })
            .flat_map(|panel| &panel.install)
            .map(|name| {
                let (mesh, it) = self.meshes[name.as_str()];
                let moving = p.install.contains(name);
                Body {
                    mesh,
                    color: (moving || p.focus.contains(name)).then_some(it.color),
                    offset_mm: if moving { p.offset_mm } else { [0.; 3] },
                }
            })
            .collect()
    }

    pub(super) fn panel(
        &self,
        page: &mut Page,
        [x, y, w, h]: [usize; 4],
        n: usize,
        j: usize,
    ) -> Result<(), String> {
        let p = &self.plan.steps[n - 1].panels[j];
        let lines = wrap(&p.caption, w - 56, 38, 2)?;
        let bodies = self.bodies(n, j);
        let (a, b) = (x + 14, y + 14);
        let (iw, ih) = (w - 28, h - 136);
        let pic = render::draw(&bodies, iw, ih, p.view.unwrap_or(VIEW), None)?;
        page.rect([x, y, w, h], 18, WHITE, Some((INK, 3)));
        page.paste([a, b, iw, ih], &pic.print);
        let mut used = vec![];
        let mut tagged = vec![];
        for (body, anchor) in bodies.iter().zip(pic.anchors) {
            if !p.install.contains(&body.mesh.name) {
                continue;
            }
            let it = self.meshes[body.mesh.name.as_str()].1;
            let [u, v] = anchor.ok_or_else(|| {
                format!("{} is hidden, change the view or offset", body.mesh.name)
            })?;
            if tagged.contains(&it.id) {
                continue;
            }
            tagged.push(it.id.clone());
            let [tx, ty] = spot(&pic.rgb, iw, ih, [u, v], &used)?;
            used.push([tx, ty]);
            let start = [a + u, b + v];
            let end = [a + tx, b + ty];
            page.line(start, end, WHITE, 6);
            page.line(start, end, INK, 3);
            page.rect([a + u - 6, b + v - 6, 12, 12], 6, INK, Some((WHITE, 2)));
            tag(page, a + tx - 31, b + ty - 24, &it.id)?;
        }
        let num = (j + 1).to_string();
        page.rect([a, b, 54, 54], 27, WHITE, Some((INK, 3)));
        page.text(
            [a + 27 - paper::measure(&num, 32, true) / 2, b + 10],
            &num,
            32,
            INK,
            true,
        )?;
        let top = y + h - 108 + (2 - lines.len()) * 21;
        for (i, line) in lines.iter().enumerate() {
            page.text([x + 28, top + i * 42], line, 38, INK, false)?;
        }
        Ok(())
    }
}
