//! Static parts often share topology. Reuse identical accessor payloads
//! without merging mesh nodes or changing object-local index values.
use super::streams::Streams;
use serde_json::{json, Value};
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct Table {
    pub entries: Vec<Value>,
    pub compact: bool,
    indices: HashMap<Vec<u32>, usize>,
    attributes: HashMap<(String, Vec<u8>), usize>,
}
impl Table {
    pub fn new(compact: bool) -> Self {
        Self {
            compact,
            ..Self::default()
        }
    }
    pub fn index(&mut self, streams: &mut Streams, ids: &[u32], wide: bool) -> usize {
        let share = self.compact && ids.len() <= 4096;
        if share {
            if let Some(&index) = self.indices.get(ids) {
                return index;
            }
        }
        let (view, off) = streams.indices(wide, ids);
        let index = self.entries.len();
        self.entries
            .push(json!({"bufferView":view,"byteOffset":off,"count":ids.len(),
            "type":"SCALAR","componentType":if wide{5125}else{5123}}));
        if share {
            self.indices.insert(ids.to_vec(), index);
        }
        index
    }
    pub fn field(
        &mut self,
        streams: &mut Streams,
        mut layout: Value,
        stride: usize,
        data: Vec<u8>,
    ) -> usize {
        let id = self.entries.len();
        let (view, offset) = if self.compact && data.len() <= 16384 {
            let key = (layout.to_string(), data);
            if let Some(&index) = self.attributes.get(&key) {
                return index;
            }
            let view = streams.attributes(stride, &key.1);
            self.attributes.insert(key, id);
            view
        } else {
            streams.attributes(stride, &data)
        };
        layout["bufferView"] = json!(view);
        if !self.compact || offset != 0 {
            layout["byteOffset"] = json!(offset);
        }
        self.entries.push(layout);
        id
    }
}
