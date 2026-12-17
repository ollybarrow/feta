//! Typed labels keep (for example) part J1 distinct from connector J1.
//! Traverse iteratively so even a long user-supplied cycle is safe.
use super::{json, Result, Value};
use crate::model::valid_name;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

const MAX_EDGES: usize = 16384;
const MAX_REASONS: usize = 128;

pub(super) fn key(kind: &str, name: &str) -> Result<String> {
    if !valid_name(name) {
        return Err(format!("invalid {kind} name in change_impact").into());
    }
    Ok(format!("{kind}:{name}"))
}

#[derive(Default)]
pub(super) struct Graph {
    nodes: BTreeSet<String>,
    declared: BTreeSet<String>,
    edges: BTreeMap<String, Vec<(String, String)>>,
    count: usize,
}

impl Graph {
    pub(super) fn has_part(&self, name: &str) -> bool {
        self.declared.contains(&format!("part:{name}"))
    }

    pub(super) fn declare(&mut self, kind: &str, name: &str) -> Result<String> {
        let id = key(kind, name)?;
        if !self.declared.insert(id.clone()) {
            return Err(format!("duplicate {id}").into());
        }
        if self.declared.len() > 8192 {
            return Err("change_impact exceeds 8192 declarations".into());
        }
        Ok(id)
    }

    pub(super) fn edge(&mut self, from: &str, to: &str, reason: &str) -> Result<()> {
        self.count += 1;
        if self.count > MAX_EDGES {
            return Err("change_impact exceeds 16384 dependency links".into());
        }
        self.nodes.insert(from.to_owned());
        self.nodes.insert(to.to_owned());
        self.edges
            .entry(from.to_owned())
            .or_default()
            .push((to.to_owned(), reason.to_owned()));
        Ok(())
    }

    fn edges(&self, from: &str) -> impl Iterator<Item = &(String, String)> {
        self.edges.get(from).into_iter().flatten()
    }

    // Back edges prove a cycle. Only report loops reachable from the change.
    fn cycles(&self, roots: &[String]) -> (usize, Vec<Value>) {
        let mut stack: Vec<_> = roots.iter().map(|s| (s.as_str(), false)).collect();
        let (mut seen, mut active) = (BTreeSet::new(), BTreeSet::new());
        let (mut count, mut cycles) = (0, Vec::new());
        while let Some((id, leave)) = stack.pop() {
            if leave {
                active.remove(id);
            } else if seen.insert(id) {
                active.insert(id);
                stack.push((id, true));
                for (next, _) in self.edges(id) {
                    if active.contains(next.as_str()) {
                        count += 1;
                        if cycles.len() < 32 {
                            cycles.push(json!({"from":id,"to":next}));
                        }
                    } else {
                        stack.push((next, false));
                    }
                }
            }
        }
        (count, cycles)
    }

    pub(super) fn report(mut self, changed: &[String], wiring: bool) -> Result<Value> {
        let mut roots = vec!["scene".to_string()];
        for part in changed {
            roots.push(key("part", part)?);
        }
        let mut reached: BTreeSet<_> = roots.iter().cloned().collect();
        if reached.len() != roots.len() {
            return Err("parts must contain distinct names".into());
        }
        self.nodes.extend(reached.iter().cloned());
        let mut pending: VecDeque<_> = roots.iter().map(|id| (id.as_str(), 0)).collect();
        let mut reasons = Vec::new();
        while let Some((from, depth)) = pending.pop_front() {
            for (to, via) in self.edges(from) {
                if reached.insert(to.clone()) {
                    pending.push_back((to, depth + 1));
                    if reasons.len() < MAX_REASONS {
                        reasons.push(json!({"item":to,"from":from,"via":via,"depth":depth+1}));
                    }
                }
            }
        }
        let names = |prefix: &str| {
            reached
                .iter()
                .filter_map(|s| s.strip_prefix(prefix))
                .collect::<Vec<_>>()
        };
        let mut recheck = vec!["inspect_geometry", "detect_interference"];
        if wiring {
            // Any changed part can become a routing obstruction.
            recheck.push("wiring");
        }
        for (tool, kinds) in [
            ("assembly", &["mate:", "group:"][..]),
            ("parametric", &["constraint:", "binding:"][..]),
            ("validate_tolerances", &["dimension:", "adjustment:"][..]),
            ("review_intent", &["intent:"][..]),
        ] {
            if reached
                .iter()
                .any(|id| kinds.iter().any(|p| id.starts_with(p)))
            {
                recheck.push(tool);
            }
        }
        let missing: Vec<_> = self
            .nodes
            .difference(&self.declared)
            .filter(|s| {
                ["part:", "wire:", "connector:", "dimension:"]
                    .iter()
                    .any(|k| s.starts_with(k))
            })
            .collect();
        let missing_parts: Vec<_> = missing
            .iter()
            .filter_map(|s| s.strip_prefix("part:"))
            .collect();
        let (cycle_count, cycles) = self.cycles(&roots);
        let reason_count = reached.len() - roots.len();
        Ok(json!({
            "changedParts":changed,"affectedParts":names("part:"),"affectedGroups":names("group:"),
            "affectedConnectors":names("connector:"),"affectedWires":names("wire:"),"affectedTies":names("tie:"),
            "affectedMates":names("mate:"),"affectedConstraints":names("constraint:"),
            "affectedBindings":names("binding:"),"affectedDimensions":names("dimension:"),
            "affectedFits":names("fit:"),"affectedStacks":names("stack:"),
            "affectedIntents":names("intent:"),"staleArtifacts":names("artifact:"),
            "missingParts":missing_parts,"missingReferences":missing,
            "cycles":cycles,"cycleCount":cycle_count,"reasons":reasons,"reasonCount":reason_count,
            "truncated":cycle_count>cycles.len() || reason_count>reasons.len(),
            "recheck":recheck,
            "scope":"Static dependencies in supplied plans and links. Review clearance, routing and undeclared outputs separately."
        }))
    }
}
