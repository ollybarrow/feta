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

    // Nominal boundary dimensions d × D × B in mm. Timken catalogue 10857,
    // printed pages 21 and 29. Only the specified base numbers are indexed.
    for (code, bore, outside, width) in [
        (603, 3, 9, 3),
        (604, 4, 12, 4),
        (605, 5, 14, 5),
        (606, 6, 17, 6),
        (607, 7, 19, 6),
        (608, 8, 22, 7),
        (6000, 10, 26, 8),
        (6200, 10, 30, 9),
        (6300, 10, 35, 11),
        (6001, 12, 28, 8),
        (6201, 12, 32, 10),
        (6301, 12, 37, 12),
        (6002, 15, 32, 9),
        (6202, 15, 35, 11),
        (6302, 15, 42, 13),
        (6003, 17, 35, 10),
        (6203, 17, 40, 12),
        (6303, 17, 47, 14),
        (6004, 20, 42, 12),
        (6204, 20, 47, 14),
        (6304, 20, 52, 15),
        (6005, 25, 47, 12),
        (6205, 25, 52, 15),
        (6305, 25, 62, 17),
        (6006, 30, 55, 13),
        (6206, 30, 62, 16),
        (6306, 30, 72, 19),
    ] {
        let mut p = Part::new(
            format!("timken:{code}"),
            "bearing",
            "Timken",
            &code.to_string(),
            TIMKEN,
            json!({"bore":bore,"outside":outside,"width":width}),
        );
        p.keywords.push_str(" deep groove ball");
        add(p);
    }

    // Side is the maximum square frame dimension from the mechanical drawing.
    for (sku, part, frame, side, length, shaft, projection, pitch) in [
        (1200, "SY42STH47-1206A", 17, 42.3, 48, 5, 24, 31),
        (1204, "SY20STH30-0604A", 8, 20.2, 30, 4, 15, 16),
        (1205, "SY28STH32-0674A", 11, 28.2, 32, 5, 20, 23),
        (2267, "SY42STH38-1684A", 17, 42.3, 38, 5, 24, 31),
    ] {
        let mut p = Part::new(
            format!("pololu:{sku}"),
            "motor",
            "Pololu",
            part,
            &format!("https://www.pololu.com/product/{sku}"),
            json!({"side":side,"length":length,"shaft":shaft,"projection":projection,"mountPitch":pitch}),
        );
        p.keywords
            .push_str(&format!(" stepper nema {frame} nema{frame}"));
        add(p);
    }
    parts
});
