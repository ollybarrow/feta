use super::geometry::V;
use crate::model::Mesh;
use serde_json::{json, Value};
use std::collections::BTreeSet;

pub(super) struct Builder<'a> {
    pub meshes: &'a [Mesh],
    pub used: BTreeSet<usize>,
    pub joints: Vec<Value>,
    pub checks: Vec<Value>,
    pub features: Vec<Value>,
    pub warnings: Vec<String>,
    pub parameters: Value,
    pub repairs: Vec<Value>,
}
impl<'a> Builder<'a> {
    pub fn new(meshes: &'a [Mesh]) -> Self {
        Self {
            meshes,
            used: Default::default(),
            joints: vec![],
            checks: vec![],
            features: vec![],
            warnings: vec![],
            parameters: json!({}),
            repairs: vec![],
        }
    }
    pub fn literal(&self, i: usize) -> String {
        // Parameters use $ at the start of unescaped strings.
        let s = &self.meshes[i].name;
        if s.starts_with('$') {
            format!("${s}")
        } else {
            s.clone()
        }
    }
    pub fn names(&self, indices: &[usize]) -> Vec<String> {
        indices
            .iter()
            .map(|&i| format!("part:{}", self.meshes[i].name))
            .collect()
    }
    pub fn joint(&mut self, mut def: Value, parts: &[usize], parent: Option<&str>, minimum: f64) {
        let nodes: Vec<_> = parts
            .iter()
            .copied()
            .filter(|i| self.used.insert(*i))
            .collect();
        if nodes.is_empty() {
            return;
        }
        def["parts"] = json!(self.names(&nodes));
        if let Some(parent) = parent {
            def["parent"] = json!(parent);
        }
        if minimum > 0. {
            self.checks
                .push(json!({"kind":"travel","joint":def["id"],"min":minimum}));
        }
        self.joints.push(def);
    }
    pub fn attached(&mut self, a: usize, b: usize, p: V, tol: f64) {
        self.checks.push(json!({"kind":"attachment","a":self.literal(a),"b":self.literal(b),"anchor":p,"max":tol}));
    }
    pub fn gap(&mut self, a: &[usize], b: &[usize], r: f64) {
        if !a.is_empty() && !b.is_empty() {
            self.checks.push(
                json!({"kind":"clearance","a":self.names(a),"b":self.names(b),
                "min":0.005*r,"probe":0.12*r}),
            );
        }
    }
    pub fn finish(mut self) -> (Value, Option<Value>) {
        let static_nodes: Vec<_> = self
            .meshes
            .iter()
            .enumerate()
            .filter(|(i, _)| !self.used.contains(i))
            .map(|(_, m)| &m.name)
            .collect();
        let found = !self.joints.is_empty();
        if !found {
            self.warnings.push(
                "No supported assembly has enough geometric evidence. No motion assumed.".into(),
            );
        }
        let analysis = json!({"recognized":found,"parts":self.meshes.len(),"movingParts":self.used.len(),
            "stationary":static_nodes,"features":self.features,"warnings":self.warnings,
            "assumptions":["Geometry only. Confidence scores are heuristic.","Y up. Distance units follow the source GLB.",
            "Motion ranges are demonstration settings. Checks cover selected pairs at sampled poses."]});
        self.checks.push(json!({"kind":"loop","max":0.00001}));
        let plan=found.then(||json!({"name":"Mechanical study","duration":6,"fps":30,
            "parameters":self.parameters,"repairs":self.repairs,"joints":self.joints,"checks":self.checks}));
        (analysis, plan)
    }
}
