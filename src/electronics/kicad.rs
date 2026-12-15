//! Deliberately narrow board interchange. Parse the embedded geometry only.
//! No footprint library, 3D model, variable or project path is resolved.
mod footprint;
mod sexp;
#[cfg(test)]
mod tests;
mod write;
use serde_json::{json, Value};
use sexp::Node;
use std::collections::{BTreeMap, BTreeSet};

type Result<T> = std::result::Result<T, String>;
type XY = [f64; 2];
type Nets = BTreeMap<u32, String>;

const BOARD_PROPERTIES: [(&str, &str); 2] = [
    ("FetaClearanceMM", "clearance_mm"),
    ("FetaEdgeClearanceMM", "edge_clearance_mm"),
];

fn layer(node: &Node) -> Result<&str> {
    node.need("layer")?.get(1)
}

fn minus(point: XY, origin: XY) -> XY {
    [point[0] - origin[0], point[1] - origin[1]]
}

fn property<'a>(f: &'a Node, name: &str) -> Result<Option<&'a str>> {
    let mut val = None;
    for node in f.list().iter().filter(|n| n.tag() == "property") {
        if node.get(1)? == name && val.replace(node.get(2)?).is_some() {
            return Err(format!("duplicate KiCad property {name}"));
        }
    }
    Ok(val)
}

fn check_graphic(node: &Node) -> Result<()> {
    if let Some(field) = node.find("layer")? {
        let name = field.get(1)?;
        if name.ends_with(".Cu") || name == "Edge.Cuts" {
            return Err(format!("unsupported KiCad {} on {name}", node.tag()));
        }
    }
    Ok(())
}

fn outline(root: &Node) -> Result<(XY, XY)> {
    let mut edges = Vec::new();
    let mut rect = None;
    let mut min = [f64::INFINITY; 2];
    let mut max = [f64::NEG_INFINITY; 2];
    for n in root.list().iter().skip(1) {
        match n.tag() {
            "general" | "version" | "generator" | "generator_version" | "paper" | "title_block"
            | "setup" | "net" | "footprint" | "segment" | "property" | "group"
            | "embedded_fonts" => continue,
            "layers" => {
                for l in n.list().iter().skip(1) {
                    let layer = l.get(1)?;
                    if layer.ends_with(".Cu") && !matches!(layer, "F.Cu" | "B.Cu") {
                        return Err("KiCad import supports two copper layers".into());
                    }
                }
                continue;
            }
            "gr_line" | "gr_rect" if layer(n)? == "Edge.Cuts" => {}
            key if key.starts_with("gr_") || key == "dimension" || key == "target" => {
                check_graphic(n)?;
                continue;
            }
            key => return Err(format!("unsupported KiCad board item {key:?}")),
        }
        let a = n.need("start")?.xy()?;
        let b = n.need("end")?.xy()?;
        for k in 0..2 {
            min[k] = min[k].min(a[k]).min(b[k]);
            max[k] = max[k].max(a[k]).max(b[k]);
        }
        if n.tag() == "gr_rect" {
            if rect.replace(()).is_some() {
                return Err("expected one rectangular board outline".into());
            }
        } else {
            edges.push((a, b));
        }
    }
    if rect.is_some() && !edges.is_empty() {
        return Err("ambiguous KiCad Edge.Cuts outline".into());
    }
    if rect.is_none() {
        let mut sides = BTreeSet::new();
        let corner = |p: XY| -> Result<u8> {
            let mut result = 0;
            for k in 0..2 {
                if p[k] == max[k] {
                    result |= 1 << k
                } else if p[k] != min[k] {
                    return Err("expected rectangular KiCad Edge.Cuts".into());
                }
            }
            Ok(result)
        };
        for (a, b) in edges {
            let (x, y) = (corner(a)?, corner(b)?);
            if !matches!(x ^ y, 1 | 2) || !sides.insert((x.min(y), x.max(y))) {
                return Err("invalid rectangular KiCad Edge.Cuts".into());
            }
        }
        if sides.len() != 4 {
            return Err("expected one rectangle or four lines on Edge.Cuts".into());
        }
    }
    let size = minus(max, min);
    if size.iter().any(|v| *v <= 0.) {
        return Err("empty KiCad board outline".into());
    }
    Ok((min, size))
}

fn net_id(node: &Node) -> Result<u32> {
    node.get(1)?
        .parse()
        .map_err(|_| "invalid KiCad net number".into())
}

fn net_name<'n>(node: &Node, nets: &'n Nets) -> Result<&'n str> {
    let id = net_id(node)?;
    let label = nets
        .get(&id)
        .ok_or_else(|| format!("unknown KiCad net {id}"))?;
    if node.list().len() > 2 && node.get(2)? != label {
        return Err("inconsistent KiCad net assignment".into());
    }
    Ok(label)
}

fn traces(root: &Node, nets: &Nets, origin: XY) -> Result<Vec<Value>> {
    let mut result: Vec<Value> = vec![];
    for (index, n) in root.many("segment").enumerate() {
        if index >= 4096 {
            return Err("too many KiCad segments".into());
        }
        let a = minus(n.need("start")?.xy()?, origin);
        let b = minus(n.need("end")?.xy()?, origin);
        let width = n.need("width")?.number(1)?;
        let net = net_name(n.need("net")?, nets)?;
        let layer = layer(n)?;
        if !matches!(layer, "F.Cu" | "B.Cu") {
            return Err("unsupported KiCad track layer".into());
        }
        // A KiCad segment describes one edge of a Feta polyline.
        if let Some(last) = result.last_mut() {
            if last["layer"] == layer && last["width_mm"] == width && last["net"] == net {
                if let Some(points) = last["points_mm"].as_array_mut() {
                    if points.last() == Some(&json!(a)) {
                        points.push(json!(b));
                        continue;
                    }
                }
            }
        }
        result.push(json!({"net":net,"layer":layer,"width_mm":width,"points_mm":[a,b]}));
    }
    Ok(result)
}

pub(super) fn import(bytes: &[u8]) -> Result<Value> {
    let root = sexp::parse(bytes)?;
    let (origin, size) = outline(&root)?;
    let name = root
        .find("title_block")?
        .map(|t| t.find("title"))
        .transpose()?
        .flatten()
        .map(|n| n.get(1))
        .transpose()?
        .filter(|s| !s.is_empty())
        .unwrap_or("KiCad board");
    let thickness = root.need("general")?.need("thickness")?.number(1)?;
    let mut nets = Nets::new();
    let mut labels = BTreeSet::new();
    for n in root.many("net") {
        let id = net_id(n)?;
        let label = n.get(2)?;
        if label.len() > 96 {
            return Err("KiCad net name exceeds 96 bytes".into());
        }
        if (id == 0) != label.is_empty()
            || !labels.insert(label)
            || nets.insert(id, label.into()).is_some()
        {
            return Err("ambiguous KiCad net names or numbers".into());
        }
    }
    nets.entry(0).or_default();
    let mut components = Vec::new();
    let mut pad_count = 0;
    let mut holes = Vec::new();
    for (index, f) in root.many("footprint").enumerate() {
        if index >= 256 {
            return Err("too many KiCad footprints".into());
        }
        pad_count += f.many("pad").count();
        if pad_count > 1024 + 128 {
            return Err("too many KiCad pads and mounting holes".into());
        }
        if let Some(c) = footprint::read(f, origin, &nets, &mut holes)? {
            components.push(c)
        }
    }
    let traces = traces(&root, &nets, origin)?;
    let mut plan = json!({"version":1,"name":name,"size_mm":size,"thickness_mm":thickness,
        "components":components,"traces":traces,"holes":holes});
    for (key, field) in BOARD_PROPERTIES {
        if let Some(value) = property(&root, key)? {
            let value = value
                .parse::<f64>()
                .ok()
                .filter(|v| v.is_finite())
                .ok_or_else(|| format!("invalid KiCad property {key}"))?;
            plan[field] = json!(value);
        }
    }
    Ok(plan)
}

pub(super) fn export(plan: &Value) -> Result<String> {
    write::board(plan)
}
