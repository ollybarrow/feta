use super::{
    entries, fs, json, slot, store, tags, text, BufRead, BufReader, Deserialize, Fault, Header,
    Path, Read, Value, MAX_HEADER, MAX_RECORD,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Search {
    id: Option<String>,
    query: Option<String>,
    tags: Option<Vec<String>>,
    limit: Option<usize>,
}

fn read(root: &Path, n: usize, full: bool) -> Result<(Header, Value), Fault> {
    let path = root.join(format!("solution-{n}.jsonl"));
    let metadata = path.symlink_metadata()?;
    if !metadata.is_file() || metadata.len() > MAX_RECORD {
        return Err("expected a regular solution file of up to 2 MiB".into());
    }
    let mut reader = BufReader::new(fs::File::open(path)?.take(MAX_RECORD + 1));
    let mut line = Vec::new();
    reader
        .by_ref()
        .take(MAX_HEADER)
        .read_until(b'\n', &mut line)?;
    if !line.ends_with(b"\n") {
        return Err("invalid solution header".into());
    }
    let header: Header = serde_json::from_slice(&line)?;
    let mut item = json!({"id":format!("solution-{n}"),"title":header.title,"tags":header.tags,
        "sourceRevision":header.source_revision,"hasPayload":header.has_payload,"hasScene":header.has_scene});
    if full {
        let mut data: Value = serde_json::from_reader(reader)?;
        if !data.is_object()
            || data["scene"].is_object() != header.has_scene
            || data["payload"].is_object() != header.has_payload
        {
            return Err("invalid saved solution".into());
        }
        item["solution"] = json!(header.solution);
        if header.has_scene {
            item["scene"] = data["scene"].take();
        }
        if header.has_payload {
            item["payload"] = data["payload"].take();
        }
    } else {
        item["excerpt"] = json!(header.solution.chars().take(200).collect::<String>());
    }
    Ok((header, item))
}

pub(in crate::operations::intelligence) fn retrieve(args: Value) -> Result<Value, Fault> {
    let req: Search = serde_json::from_value(args)?;
    if let Some(id) = req.id {
        if req.query.is_some() || req.tags.is_some() || req.limit.is_some() {
            return Err("use id alone for a complete solution".into());
        }
        let n = slot(&id).ok_or("invalid solution id")?;
        return read(&store("solutions-v1", false)?, n, true).map(|(_, item)| item);
    }
    let limit = req.limit.unwrap_or(5);
    if !(1..=20).contains(&limit) {
        return Err("limit must be 1 to 20".into());
    }
    let filter = tags(&req.tags.unwrap_or_default())?;
    if let Some(query) = &req.query {
        text(query, "query", 256)?;
    }
    let query = req.query.unwrap_or_default().to_lowercase();
    let root = store("solutions-v1", false)?;
    let mut hits = Vec::new();
    let mut skipped = 0;
    for n in entries(&root)? {
        let Ok((header, item)) = read(&root, n, false) else {
            skipped += 1;
            continue;
        };
        let tags = header
            .tags
            .iter()
            .map(|t| t.to_lowercase())
            .collect::<Vec<_>>();
        if !filter.iter().all(|tag| tags.contains(tag)) {
            continue;
        }
        let title = header.title.to_lowercase();
        let solution = header.solution.to_lowercase();
        let score: Option<usize> = query
            .split_whitespace()
            .map(|term| {
                if title.contains(term) {
                    Some(3)
                } else if tags.iter().any(|t| t.contains(term)) {
                    Some(2)
                } else if solution.contains(term) {
                    Some(1)
                } else {
                    None
                }
            })
            .sum();
        if let Some(score) = score {
            hits.push(((score, n), item));
        }
    }
    hits.sort_unstable_by_key(|(rank, _)| std::cmp::Reverse(*rank));
    let total = hits.len();
    let matches: Vec<_> = hits.into_iter().take(limit).map(|(_, item)| item).collect();
    Ok(json!({"total":total,"skipped":skipped,"matches":matches}))
}
