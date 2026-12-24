//! Print a panel at actual size. Sheet coordinates are measured from the
//! lower left of the projected panel, page coordinates from the paper corner.
mod print;
use super::{document, Point};
use crate::model::{Plane, ProfileExtrusion};
use serde_json::{json, Value};

const PT: f64 = 72. / 25.4;
const MARGIN: Point = [20., 40.];
const BLEED: f64 = 6.;

struct Panel<'a> {
    name: &'a str,
    heading: String,
    orientation: &'static str,
    paths: Vec<Vec<Point>>,
    marks: Vec<Point>,
    size: Point,
}

impl<'a> Panel<'a> {
    fn project(
        name: &'a str,
        spec: &ProfileExtrusion,
        reverse: bool,
        revision: u64,
    ) -> Result<Self, String> {
        let orientation = match (spec.plane, reverse) {
            (Plane::Xy, false) => "From +Z     Right +X     Up +Y",
            (Plane::Xy, true) => "From -Z     Right -X     Up +Y",
            (Plane::Yz, false) => "From +X     Right -Z     Up +Y",
            (Plane::Yz, true) => "From -X     Right +Z     Up +Y",
            (Plane::Xz, false) => "From +Y     Right +X     Up -Z",
            (Plane::Xz, true) => "From -Y     Right -X     Up -Z",
        };
        let project = |[a, b]: Point| {
            let [x, y] = match spec.plane {
                Plane::Xy => [a, b],
                Plane::Yz => [-b, a],
                Plane::Xz => [a, -b],
            };
            [if reverse { -x } else { x }, y].map(|v| v * 1000.)
        };
        let mut paths = spec.rings()?;
        let mut low = [f64::INFINITY; 2];
        let mut high = [f64::NEG_INFINITY; 2];
        for p in paths[0].iter().copied().map(project) {
            for i in 0..2 {
                low[i] = low[i].min(p[i]);
                high[i] = high[i].max(p[i]);
            }
        }
        let size = [high[0] - low[0], high[1] - low[1]];
        let sheet = |point| {
            let [x, y] = project(point);
            [x - low[0], y - low[1]]
        };
        for p in paths.iter_mut().flatten() {
            *p = sheet(*p);
        }
        let [u, v, _] = spec.plane.axes();
        let marks = spec.bores().map(|(p, _, _)| sheet([p[u], p[v]])).collect();
        let side = if reverse { "     /     MIRRORED" } else { "" };
        Ok(Self {
            name,
            heading: format!("FETA     /     DRILL TEMPLATE     /     REV {revision}{side}"),
            orientation,
            paths,
            marks,
            size,
        })
    }
}

struct Layout {
    page: Point,
    step: Point,
    grid: [usize; 2],
}

impl Layout {
    fn new(page: Point, size: Point) -> Self {
        let step: Point = std::array::from_fn(|i| page[i] - 2. * MARGIN[i]);
        // A small outside allowance keeps the cut edges off registration marks.
        let grid = std::array::from_fn(|i| ((size[i] + 4.) / step[i]).ceil() as usize);
        Self { page, step, grid }
    }

    fn count(&self) -> usize {
        self.grid[0].saturating_mul(self.grid[1])
    }
}

pub(crate) struct Template {
    pub bytes: Vec<u8>,
    pub marks: Vec<Point>,
    pub info: Value,
}

pub(crate) fn render(
    name: &str,
    spec: &ProfileExtrusion,
    paper: &str,
    reverse: bool,
    revision: u64,
) -> Result<Template, String> {
    let panel = Panel::project(name, spec, reverse, revision)?;
    let [w, h] = match paper {
        "A4" => [210., 297.],
        "Letter" => [215.9, 279.4],
        _ => return Err("expected A4 or Letter paper".into()),
    };
    let layout = [[w, h], [h, w]]
        .map(|page| Layout::new(page, panel.size))
        .into_iter()
        .min_by_key(|l| {
            (
                l.count(),
                (panel.size[0] > panel.size[1]) != (l.page[0] > l.page[1]),
            )
        })
        .unwrap();
    if layout.count() > 16 {
        return Err("template exceeds 16 sheets at full size".into());
    }
    let [cols, rows] = layout.grid;
    let mut streams = Vec::new();
    let mut tiles = Vec::new();
    for row in 0..rows {
        for col in 0..cols {
            let offset: Point = std::array::from_fn(|i| {
                let padding = (layout.grid[i] as f64 * layout.step[i] - panel.size[i]) / 2.;
                MARGIN[i] + padding - [col, rows - 1 - row][i] as f64 * layout.step[i]
            });
            streams.push(layout.page_stream(&panel, paper, col, row, offset));
            tiles.push(json!({"column":col+1,"row":row+1,"page":streams.len(),"offsetMm":offset}));
        }
    }
    let [x, y] = layout.page.map(|m| m * PT);
    let bytes = document::pdf(&format!("{x:.6} {y:.6}"), "Helvetica", &streams);
    let info = json!({"paper":paper,"pageSizeMm":layout.page,"panelSizeMm":panel.size,
        "scale":1,"orientation":panel.orientation,"reverse":reverse,
        "columns":cols,"rows":rows,"tiles":tiles,"stepMm":layout.step,"overlapMm":2.*BLEED,
        "instructions":"Print one sheet per page at actual size (100%). Verify both 50 mm bars. Trim one edge per seam to the registration ticks and align the overlaps."});
    Ok(Template {
        bytes,
        marks: panel.marks,
        info,
    })
}
