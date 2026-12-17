//! Validate a rectangular board boundary and recover its drawing origin.
use super::{check_graphic, layer, minus, Node, Result, XY};
use std::collections::BTreeSet;

pub(super) fn outline(root: &Node) -> Result<(XY, XY)> {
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
