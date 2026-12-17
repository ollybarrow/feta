use super::super::context::kind as shape_name;
use super::{
    center, holes,
    terms::{words, Words},
};
use crate::model::{math::V, Mesh, Shape};
use serde_json::{json, Value};

pub(super) struct Search<'a> {
    pub subject: &'a str,
    pub terms: Words,
    pub budget: usize,
    pub skipped: usize,
}

impl Search<'_> {
    pub fn candidate(
        &mut self,
        m: &Mesh,
        shape: &Shape,
        accepts: impl Fn(V) -> bool,
    ) -> Option<(u8, Value)> {
        let name = words(&m.name);
        let kind = shape_name(shape);
        let mut tags = words(kind);
        tags.extend(name.iter().cloned());
        let hole = self.terms.contains("hole");
        let exact = self.subject == m.name.to_lowercase();
        if !exact
            && !self
                .terms
                .iter()
                .all(|t| tags.contains(t) || (hole && matches!(t.as_str(), "mount" | "hole")))
        {
            return None;
        }
        let mut features = vec![];
        if hole {
            match holes::find(shape, m, &mut self.budget) {
                Some(found) if !found.is_empty() => {
                    features = found.into_iter().filter(|f| accepts(f.center_m)).collect();
                    if features.is_empty() {
                        return None;
                    }
                }
                None => self.skipped += 1,
                _ => {}
            }
            if features.is_empty() && !name.contains("hole") && !exact {
                return None;
            }
        }
        let center = center(m);
        if features.is_empty() && !accepts(center) {
            return None;
        }
        let (score, reason) = if exact {
            (5, "exact name")
        } else if !features.is_empty() {
            if self.terms.contains("mount") && !name.contains("mount") {
                (2, "bore candidate, mounting purpose unverified")
            } else {
                (4, "geometry matches bore query")
            }
        } else if hole {
            (1, "name suggests a hole, geometry unverified")
        } else if self.terms.is_empty() {
            (2, "position matches")
        } else if self.terms.is_subset(&name) {
            (3, "name or synonym matches")
        } else {
            (2, "shape and search terms match")
        };
        let mut item = json!({"name":m.name,"shape":kind,"centerM":center,"reason":reason});
        if !features.is_empty() {
            item["featureCount"] = json!(features.len());
            item["features"] = json!(features.iter().take(8).collect::<Vec<_>>());
        }
        Some((score, item))
    }
}
