use super::{Feature, Findings, Kind, EPS};
use crate::model::Sets;
use serde_json::{json, Value};
use std::collections::BTreeMap;

const MAX_PAIRS: usize = 4_000_000;

pub(super) fn contacts(
    items: &[Feature<'_>],
    clearance: f64,
    issues: &mut Findings,
) -> Result<Sets, String> {
    let mut sets = Sets::new(items.len());
    let mut order: Vec<_> = (0..items.len()).collect();
    order.sort_by(|&i, &j| items[i].bounds[0][0].total_cmp(&items[j].bounds[0][0]));
    let mut budget = MAX_PAIRS;
    for (k, &i) in order.iter().enumerate() {
        let a = &items[i];
        for &j in &order[k + 1..] {
            let b = &items[j];
            if b.bounds[0][0] > a.bounds[1][0] + clearance + EPS {
                break;
            }
            budget = budget
                .checked_sub(1)
                .ok_or("PCB geometry exceeds the four million candidate pair budget")?;
            if a.layers & b.layers == 0
                || a.bounds[0][1] > b.bounds[1][1] + clearance + EPS
                || b.bounds[0][1] > a.bounds[1][1] + clearance + EPS
            {
                continue;
            }
            if a.kind == Kind::Body || b.kind == Kind::Body {
                if a.kind == b.kind && a.shape.gap(b.shape) < -EPS {
                    issues
                        .warn(|| format!("Component bodies {} and {} overlap.", a.label, b.label));
                }
                continue;
            }
            if a.copper() && b.copper() {
                let gap = a.shape.gap(b.shape);
                if !a.net.is_empty() && a.net == b.net {
                    if gap <= EPS {
                        sets.join(i as u32, j as u32);
                    }
                } else if gap <= EPS {
                    issues.warn(|| {
                        format!(
                            "Copper short between {} ({:?}) and {} ({:?}).",
                            a.label, a.net, b.label, b.net
                        )
                    });
                } else if gap + EPS < clearance {
                    issues.warn(|| {
                        format!(
                            "Copper clearance between {} and {} is {gap:.4} mm, below {clearance} mm.",
                            a.label, b.label
                        )
                    });
                }
                continue;
            }
            // The surrounding through pad already covers drill-to-copper
            // spacing. Surface traces can terminate at their own drill.
            if (a.kind == Kind::Drill && b.copper()) || (b.kind == Kind::Drill && a.copper()) {
                continue;
            }
            let gap = a.shape.gap(b.shape);
            if gap <= EPS || gap + EPS < clearance {
                issues.warn(|| {
                    format!(
                        "Drill clearance violation between {} and {} ({gap:.4} mm).",
                        a.label, b.label
                    )
                });
            }
        }
    }
    Ok(sets)
}

pub(super) fn connectivity(
    items: &[Feature<'_>],
    mut sets: Sets,
    issues: &mut Findings,
) -> Vec<Value> {
    let mut groups: BTreeMap<&str, BTreeMap<u32, Vec<&Feature<'_>>>> = BTreeMap::new();
    for (i, feature) in items.iter().enumerate() {
        if !feature.net.is_empty() {
            groups
                .entry(feature.net)
                .or_default()
                .entry(sets.root(i as u32))
                .or_default()
                .push(feature);
        }
    }
    let mut nets = Vec::new();
    for (name, islands) in groups {
        let mut pads = vec![];
        let mut isolated = 0;
        let mut connected_groups = vec![];
        for group in islands.values() {
            let names: Vec<_> = group
                .iter()
                .filter(|f| f.kind == Kind::Pad)
                .map(|f| &f.label)
                .collect();
            if names.is_empty() {
                isolated += 1;
                issues.warn(|| {
                    format!(
                        "Net {name:?} has isolated copper at {} with no pad.",
                        group[0].label
                    )
                });
            } else {
                pads.extend_from_slice(&names);
                connected_groups.push(names);
            }
        }
        if connected_groups.len() > 1 {
            issues.warn(|| {
                format!(
                    "Net {name:?} has {} disconnected pad groups.",
                    connected_groups.len()
                )
            });
        }
        nets.push(
            json!({"name":name,"pads":pads,"connected":islands.len()==1 && isolated==0,
            "groups":connected_groups,"isolated_copper":isolated}),
        );
    }
    nets
}
