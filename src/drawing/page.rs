use super::{Mesh, Point, Segment, View};

#[derive(Clone, Copy)]
pub(super) enum Ink {
    Geometry,
    Dimension,
    Guide,
    Title,
}

pub(super) struct Label {
    pub at: Point,
    pub text: String,
    pub size: f64,
    pub ink: Ink,
}

#[derive(Default)]
pub(super) struct Page {
    pub lines: Vec<(Segment, Ink)>,
    pub labels: Vec<Label>,
}

impl Page {
    pub fn geometry(lines: Vec<Segment>) -> Self {
        Self {
            lines: lines.into_iter().map(|s| (s, Ink::Geometry)).collect(),
            labels: Vec::new(),
        }
    }

    fn label(&mut self, at: Point, size: f64, text: impl Into<String>, ink: Ink) {
        self.labels.push(Label {
            at,
            size,
            text: text.into(),
            ink,
        });
    }

    fn line(&mut self, a: Point, b: Point, ink: Ink) {
        self.lines.push(([a, b], ink));
    }

    fn dimensions(&mut self, [left, bottom]: Point, [right, top]: Point, [w, h]: Point) {
        use Ink::Dimension as dim;
        if w > 0. {
            let y = bottom - 7.;
            self.line([left - 2., y], [right + 2., y], dim);
            for x in [left, right] {
                self.line([x, bottom - 1.5], [x, y - 2.], dim);
                self.line([x - 1., y - 1.], [x + 1., y + 1.], dim);
            }
            let width = measure(w);
            self.label(
                [(left + right) * 0.5 - 1.2 * width.len() as f64, y - 5.],
                4.,
                width,
                dim,
            );
        }
        if h > 0. {
            let x = right + 7.;
            self.line([x, bottom - 2.], [x, top + 2.], dim);
            for y in [bottom, top] {
                self.line([right + 1.5, y], [x + 2., y], dim);
                self.line([x - 1., y - 1.], [x + 1., y + 1.], dim);
            }
            self.label([x + 3., (bottom + top) * 0.5 - 1.3], 4., measure(h), dim);
        }
    }
}

fn measure(n: f64) -> String {
    if n.abs() >= 1e7 || (n != 0. && n.abs() < 0.001) {
        return format!("{n:.3e}");
    }
    format!("{n:.3}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_owned()
}

fn bounds(points: impl Iterator<Item = Point>) -> (Point, Point) {
    let mut min = [f64::INFINITY; 2];
    let mut max = [f64::NEG_INFINITY; 2];
    for p in points {
        for i in 0..2 {
            min[i] = min[i].min(p[i]);
            max[i] = max[i].max(p[i]);
        }
    }
    (min, [max[0] - min[0], max[1] - min[1]])
}

// Third-angle placement. All views share a scale and aligned centres.
// Dimensions use model millimetres, independent of the paper transform.
pub(super) fn sheet(
    drawings: Vec<(View, Vec<Segment>)>,
    meshes: &[&Mesh],
    section: Option<f64>,
) -> Page {
    use Ink::*;
    let multi = drawings.len() > 1;
    let parts = meshes.len();
    let mut page = Page::default();
    for x in [8., 412.] {
        page.line([x, 8.], [x, 289.], Guide);
    }
    for y in [8., 23., 269., 289.] {
        page.line([8., y], [412., y], Guide);
    }
    let title = if let Some(depth) = section {
        format!(
            "SECTION   /   {} = {} mm",
            drawings[0].0.axis(),
            measure(depth)
        )
    } else {
        "ORTHOGRAPHIC DRAWING".into()
    };
    page.label([15., 276.], 7.5, "FETA", Title);
    page.line([41., 274.], [41., 284.], Dimension);
    page.label([48., 277.], 5., title, Title);
    page.label([356., 277.], 4.5, "UNITS   mm", Dimension);
    page.label(
        [15., 14.],
        3.8,
        format!(
            "{parts} PART{}    /    THIRD ANGLE",
            if parts == 1 { "" } else { "S" }
        ),
        Title,
    );
    page.label([321., 14.], 3.8, "A3    /    DO NOT SCALE DRAWING", Title);
    // Measure the entire indexed model, even where occlusion hid an edge.
    let boxes: Vec<_> = drawings
        .iter()
        .map(|(view, lines)| {
            if section.is_some() {
                return bounds(lines.iter().flatten().copied());
            }
            bounds(meshes.iter().flat_map(|m| {
                m.indices.iter().map(|&i| {
                    let [x, y, _] = view.project(m.positions[i as usize]);
                    [x, y]
                })
            }))
        })
        .collect();
    let (width, height) = if multi { (202., 123.) } else { (404., 246.) };
    let scale = boxes.iter().fold(f64::INFINITY, |fit, (_, [w, h])| {
        fit.min((width - 60.) / w).min((height - 43.) / h)
    });
    if multi {
        page.line([210., 23.], [210., 269.], Guide);
        page.line([8., 146.], [412., 146.], Guide);
        page.label([223., 251.], 5., "OVERALL DIMENSIONS", Title);
        let [x, y] = boxes[0].1;
        let z = boxes[1].1[0];
        for (i, (name, value)) in [("X   WIDTH", x), ("Y   HEIGHT", y), ("Z   DEPTH", z)]
            .into_iter()
            .enumerate()
        {
            let y = 225. - 24. * i as f64;
            page.line([223., y + 12.], [398., y + 12.], Guide);
            page.label([223., y], 4., name, Title);
            page.label([326., y], 6., format!("{} mm", measure(value)), Dimension);
        }
        page.line([223., 165.], [398., 165.], Guide);
    }
    for ((view, lines), (min, size)) in drawings.into_iter().zip(boxes) {
        let x = if multi && matches!(view, View::Side) {
            210.
        } else {
            8.
        };
        let y = if multi && matches!(view, View::Top) {
            146.
        } else {
            23.
        };
        page.label([x + 7., y + height - 11.], 4.5, view.label(), Title);
        let origin = [
            x + width * 0.5 - 12. - scale * size[0] * 0.5,
            y + height * 0.5 - scale * size[1] * 0.5,
        ];
        let project = |p: Point| std::array::from_fn(|i| origin[i] + (p[i] - min[i]) * scale);
        page.lines
            .extend(lines.into_iter().map(|s| (s.map(project), Geometry)));
        let corner = std::array::from_fn(|i| origin[i] + scale * size[i]);
        page.dimensions(origin, corner, size);
    }
    page
}
