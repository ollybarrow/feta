mod hardware;

use super::{json, Value, LICENSE, TIMKEN};
use flate2::read::GzDecoder;
use std::collections::BTreeMap;
use std::sync::{Arc, LazyLock};

type Pad = (String, f64, f64);
type Row = (String, String, String, String, String);
type Footprints = BTreeMap<String, ([f64; 4], Vec<Pad>)>;

pub(super) struct Layout {
    pub footprint: String,
    pub pads: Vec<Pad>,
    pub center: [f64; 2],
    dimensions: Value,
}

pub(super) struct Part {
    pub id: String,
    pub kind: &'static str,
    pub brand: String,
    pub part_number: String,
    pub source: String,
    pub dimensions: Value,
    pub layout: Option<Arc<Layout>>,
    pub family: String,
    pub keywords: String,
}

impl Part {
    pub(super) fn new(
        id: String,
        kind: &'static str,
        brand: &str,
        number: &str,
        source: &str,
        dimensions: Value,
    ) -> Self {
        Self {
            keywords: format!("{id} {kind} {brand} {number}").to_lowercase(),
            id,
            kind,
            brand: brand.into(),
            part_number: number.into(),
            source: source.into(),
            dimensions,
            layout: None,
            family: String::new(),
        }
    }

    pub(super) fn number(&self, key: &str) -> Option<f64> {
        self.dimensions[key].as_f64()
    }

    // Dimensions in the mounting plane (X, Z), then normal to it (+Y).
    pub(super) fn size(&self) -> (f64, f64, Option<f64>) {
        let mm = |k| self.number(k).unwrap();
        match self.kind {
            "bearing" => (mm("outside"), mm("outside"), self.number("width")),
            "motor" => (
                mm("side"),
                mm("side"),
                Some(mm("length") + mm("projection")),
            ),
            _ => (mm("width"), mm("depth"), self.number("height")),
        }
    }

    pub(super) fn info(&self) -> Value {
        let (width, depth, height) = self.size();
        let mut value = json!({"id":self.id,"kind":self.kind,"brand":self.brand,
            "partNumber":self.part_number,"sourceUrl":self.source,
            "dimensionsMm":self.dimensions,"widthMm":width,"depthMm":depth,
            "source":if self.id.starts_with("user:"){"user"} else if self.layout.is_some() {"KiCad 9.0.2"} else {"catalogue"}});
        if let Some(h) = height {
            value["heightMm"] = json!(h);
        }
        if let Some(layout) = &self.layout {
            value["footprint"] = json!(layout.footprint);
            value["padCount"] = json!(layout.pads.len());
            value["envelope"] = json!("front courtyard bounds");
            let (library, name) = layout.footprint.split_once(':').unwrap();
            value["footprintUrl"]=json!(format!("https://gitlab.com/kicad/libraries/kicad-footprints/-/blob/9.0.2/{library}.pretty/{name}.kicad_mod"));
            if !self.family.is_empty() {
                value["symbol"] = json!(format!("{}:{}", self.family, self.part_number));
                value["symbolUrl"] = json!(format!(
                    "https://gitlab.com/kicad/libraries/kicad-symbols/-/blob/9.0.2/{}.kicad_sym",
                    self.family
                ));
            }
            value["attribution"] = json!(LICENSE);
        }
        value
    }
}

// The embedded table is generated offline from well-defined KiCad releases.
// The library stays compressed until first use. Shared packages retain a
// single copy of their pad positions even across hundreds of part numbers.
pub(super) static LIBRARY: LazyLock<BTreeMap<String, Part>> = LazyLock::new(|| {
    let mut parts = BTreeMap::new();
    let mut add = |p: Part| {
        assert!(parts.insert(p.id.clone(), p).is_none());
    };
    let data = GzDecoder::new(&include_bytes!("data/kicad.json.gz")[..]);
    let (rows, footprints): (Vec<Row>, Footprints) =
        serde_json::from_reader(data).expect("bundled placement index");
    let layouts: BTreeMap<_, _> = footprints
        .into_iter()
        .map(|(key, ([left, top, right, bottom], pads))| {
            // Round subtraction noise to a nanometre for inclusive size filters.
            let span = |x: f64| (x * 1e6).round() / 1e6;
            let layout = Layout {
                footprint: key.clone(),
                pads,
                center: [(left + right) / 2., (top + bottom) / 2.],
                dimensions: json!({"width":span(right-left),"depth":span(bottom-top)}),
            };
            (key, Arc::new(layout))
        })
        .collect();
    for (family, name, brand, url, footprint) in rows {
        let layout = &layouts[&footprint];
        let kind = if family.is_empty() || family.starts_with("Connector") {
            "connector"
        } else {
            "electronics"
        };
        let mut part = Part::new(
            format!("kicad:{name}"),
            kind,
            &brand,
            &name,
            &url,
            layout.dimensions.clone(),
        );
        part.keywords
            .push_str(&format!(" {family} {footprint}").to_lowercase());
        part.layout = Some(Arc::clone(layout));
        part.family = family;
        add(part);
    }

    hardware::populate(add);
    parts
});
