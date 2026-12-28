use super::*;

// Show axis-aligned hardware side-on at the same scale, even when some
// screws are vertical in the model. Only the thumbnail is reoriented.
fn axis(mesh: &Mesh) -> (usize, [f32; 3]) {
    let mut lo = [f32::INFINITY; 3];
    let mut hi = [f32::NEG_INFINITY; 3];
    for v in &mesh.positions {
        for i in 0..3 {
            lo[i] = lo[i].min(v[i]);
            hi[i] = hi[i].max(v[i]);
        }
    }
    let mut spans: [f32; 3] = std::array::from_fn(|i| hi[i] - lo[i]);
    let long = (0..3)
        .max_by(|&a, &b| spans[a].total_cmp(&spans[b]))
        .unwrap();
    spans.rotate_left(long);
    (long, spans)
}

impl Book<'_> {
    pub(super) fn prepare(&mut self) -> Result<(), String> {
        let mut scale = f32::INFINITY;
        for it in self.items {
            for name in &it.members {
                let Some((mesh, _)) = self.meshes.get(name.as_str()) else {
                    return Err(format!("missing model part {name}"));
                };
                if it.kind == "screw" {
                    let (_, [w, h, _]) = axis(mesh);
                    scale = scale.min(128. / w).min(74. / h);
                }
            }
        }
        for it in self.items {
            let Some(m) = it.members.first() else {
                self.samples.push(None);
                continue;
            };
            let mesh = self.meshes[m.as_str()].0;
            let mut sample;
            let (mesh, view, scale) = if it.kind == "screw" {
                let (long, _) = axis(mesh);
                sample = mesh.clone();
                for v in &mut sample.positions {
                    v.rotate_left(long);
                }
                (&sample, [0., 0., 1.], Some(scale))
            } else {
                (mesh, VIEW, None)
            };
            let body = Body {
                mesh,
                color: Some(it.color),
                offset_mm: [0.; 3],
            };
            self.samples.push(Some(
                render::draw(&[body], THUMB[0], THUMB[1], view, scale)?.print,
            ));
        }
        Ok(())
    }
    pub(super) fn sample(
        &self,
        page: &mut Page,
        i: usize,
        x: usize,
        y: usize,
    ) -> Result<(), String> {
        if let Some(rgb) = &self.samples[i] {
            page.paste([x, y, THUMB[0], THUMB[1]], rgb);
            if self.items[i].kind == "screw" {
                let xs = rgb
                    .as_chunks::<3>()
                    .0
                    .iter()
                    .enumerate()
                    .filter(|(_, p)| **p != WHITE)
                    .map(|(i, _)| x + i / 2 % THUMB[0]);
                if let (Some(a), Some(b)) = (xs.clone().min(), xs.max()) {
                    page.line([a, y + 91], [b, y + 91], INK, 2);
                    for t in [a, b] {
                        page.line([t, y + 86], [t, y + 96], INK, 2);
                    }
                }
            }
        } else {
            let name = &self.items[i].item;
            for (j, line) in panels::wrap(name, 136, 24, 3)?.iter().enumerate() {
                page.text([x + 4, y + 4 + j * 26], line, 24, INK, false)?;
            }
        }
        Ok(())
    }
}
