//! Offline retrieval over the registered descriptors. A match only ever points
//! to a real tool. Search does not execute tools or consult the live scene.
mod aliases;
mod terms;
use super::{group, protocol};
use serde_json::Value;
use std::{
    cmp::Reverse,
    collections::{BTreeMap, BTreeSet},
    sync::LazyLock,
};
pub(in crate::operations) use terms::near;
use terms::{terms, words, GENERIC};

pub(super) struct Hit {
    pub info: &'static Value,
    pub group: &'static str,
    pub matched: Vec<&'static str>,
    score: usize,
    exact: bool,
}

struct Document {
    info: &'static Value,
    group: &'static str,
    name: &'static str,
    identifier: String,
    words: BTreeMap<String, usize>,
    aliases: Vec<(&'static str, Vec<String>)>,
}

struct Index {
    documents: Vec<Document>,
    frequency: BTreeMap<String, usize>,
    spelling: BTreeSet<String>,
}

static INDEX: LazyLock<Index> = LazyLock::new(|| {
    let mut documents = Vec::new();
    let mut frequency = BTreeMap::new();
    let mut spelling = BTreeSet::new();
    for info in protocol::catalogue() {
        let name = info["name"].as_str().unwrap();
        let group = group(name);
        let mut fields = BTreeMap::new();
        let description = info["description"].as_str().unwrap();
        // Count a term at most once per tool, in its strongest field.
        for (field, weight) in [(description, 1), (group, 3), (name, 6)] {
            for word in words(field) {
                if weight > 1 {
                    spelling.insert(word.clone());
                }
                fields.insert(word, weight);
            }
        }
        for word in fields.keys() {
            *frequency.entry(word.clone()).or_default() += 1;
        }
        let aliases = aliases::for_tool(name)
            .map(|phrase| {
                let terms = words(phrase).collect::<Vec<_>>();
                // Keep the original spellings too. A typo in "disassemble"
                // can be one edit from its alias but two from "disassembly".
                spelling.extend(phrase.split_whitespace().map(str::to_owned));
                spelling.extend(terms.iter().cloned());
                (phrase, terms)
            })
            .collect();
        documents.push(Document {
            info,
            name,
            identifier: name.replace('_', ""),
            group,
            words: fields,
            aliases,
        });
    }
    Index {
        documents,
        frequency,
        spelling,
    }
});

// Give task phrases weight comparable to rare name tokens. Sum the
// strongest phrase and the distinct terms, never repeated occurrences.
const TASK_WEIGHT: usize = 48;

impl Document {
    fn score(
        &'static self,
        identifier: &str,
        terms: &BTreeSet<String>,
        keywords: &[&str],
    ) -> Option<Hit> {
        let mut hit = Hit {
            exact: self.identifier == identifier,
            info: self.info,
            group: self.group,
            matched: vec![],
            score: 0,
        };
        // Match phrase concepts regardless of intervening words. Only the
        // strongest synonym counts, so a long list cannot inflate a score.
        if let Some((phrase, keys)) = self
            .aliases
            .iter()
            .filter(|(_, keys)| keys.iter().all(|w| terms.contains(w)))
            .max_by_key(|(_, keys)| keys.len())
        {
            hit.score = TASK_WEIGHT * keys.len();
            hit.matched.push(phrase);
        }
        for &word in keywords {
            if let Some((key, weight)) = self.words.get_key_value(word) {
                // Integer inverse document frequency keeps rare engineering
                // terms useful even when a group contains many similar tools.
                let rarity = (INDEX.documents.len() / INDEX.frequency[word]).ilog2() as usize + 1;
                hit.score += weight * rarity;
                if !hit.matched.contains(&key.as_str()) {
                    hit.matched.push(key);
                }
            }
        }
        if hit.exact {
            hit.matched = vec![self.name];
        } else if hit.matched.is_empty() {
            return None;
        }
        Some(hit)
    }
}

pub(super) fn find(query: &str, filter: Option<&str>, ranked: bool) -> Vec<Hit> {
    if ranked {
        let identifier = query.replace(['_', '-', ' '], "").to_ascii_lowercase();
        let terms = terms(query);
        let keywords: Vec<_> = terms
            .iter()
            .filter(|w| !GENERIC.contains(*w) && !w.chars().all(char::is_numeric))
            .map(String::as_str)
            // Ambiguous verbs need a design context in longer requests.
            // Match those through phrases such as "open STEP" instead.
            .filter(|&word| terms.len() == 1 || !matches!(word, "translate" | "open"))
            .collect();
        let mut hits = INDEX
            .documents
            .iter()
            .filter(|doc| filter.is_none_or(|f| doc.group == f))
            .filter_map(|doc| doc.score(&identifier, &terms, &keywords))
            .collect::<Vec<_>>();
        // Drop incidental single-word matches when a request has a much
        // stronger interpretation. Keep independent tasks in compound briefs.
        // Leave broad keyword searches (like "resin") unpruned.
        let best = hits.iter().map(|h| h.score).max().unwrap_or_default();
        let minimum = if keywords.len() > 1 || best >= 2 * TASK_WEIGHT {
            TASK_WEIGHT.min(best / 2)
        } else {
            0
        };
        hits.retain(|hit| hit.exact || hit.score >= minimum);
        hits.sort_by_key(|hit| Reverse((hit.exact, hit.score)));
        return hits;
    }

    // Keep literal AND/substring semantics and the original unfiltered page
    // order (group, then registration order) for existing catalogue clients.
    let terms = query
        .split_whitespace()
        .map(|s| s.replace('_', " ").to_lowercase())
        .collect::<Vec<_>>();
    let mut hits = Vec::new();
    for info in protocol::catalogue() {
        let name = info["name"].as_str().unwrap();
        let group = group(name);
        if filter.is_some_and(|f| group != f) {
            continue;
        }
        if !terms.is_empty() {
            let description = info["description"].as_str().unwrap();
            let text = format!("{group} {} {description}", name.replace('_', " ")).to_lowercase();
            if !terms.iter().all(|s| text.contains(s)) {
                continue;
            }
        }
        hits.push(Hit {
            exact: false,
            info,
            group,
            matched: vec![],
            score: 0,
        });
    }
    hits.sort_by_key(|hit| hit.group);
    hits
}
