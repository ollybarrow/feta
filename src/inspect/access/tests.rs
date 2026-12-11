use super::{meshopt::EXT, Document};
use crate::inspect::part_bounds;
use meshopt_rs::{
    index::buffer::encode_index_buffer,
    vertex::buffer::{encode_vertex_buffer, encode_vertex_buffer_bound},
};
use serde_json::{json, Value};
use tempfile::NamedTempFile;

fn write(doc: &Value, bin: &[u8]) -> NamedTempFile {
    let file = crate::glb::container(&serde_json::to_vec(doc).unwrap(), bin).unwrap();
    let tmp = NamedTempFile::new().unwrap();
    std::fs::write(tmp.path(), file).unwrap();
    tmp
}

fn attributes<T>(data: &[T]) -> Vec<u8> {
    let mut bytes = vec![0; encode_vertex_buffer_bound(data.len(), size_of::<T>())];
    let n = encode_vertex_buffer(&mut bytes, data, Default::default()).unwrap();
    bytes.truncate(n);
    bytes
}

fn fixture(stride: usize, indices: [u32; 3]) -> (Value, Vec<u8>) {
    // The encoder batches several attributes of the same width into one view.
    let mut positions = [[0f32, 0., 1.]; 6];
    positions[3..].copy_from_slice(&[[-1., 0., 0.], [1., 0., 0.], [0., 2., 0.]]);
    let mut bin = attributes(&positions.map(|p| p.map(f32::to_le_bytes)));
    let vertices = bin.len();
    bin.resize(vertices.next_multiple_of(4), 0);
    let start = bin.len();
    let mut stream = [0; 64];
    let len = encode_index_buffer(&mut stream, &indices, Default::default()).unwrap();
    bin.extend_from_slice(&stream[..len]);
    bin.resize(bin.len().next_multiple_of(4), 0);
    let image = bin.len();
    png::Encoder::new(&mut bin, 1, 1)
        .write_header()
        .unwrap()
        .write_image_data(&[128])
        .unwrap();
    let size = bin.len();
    let doc = json!({
        "asset":{"version":"2.0"}, "extensionsRequired":[EXT], "extensionsUsed":[EXT],
        "nodes":[{"mesh":0,"name":"sail"}],"scenes":[{"nodes":[0]}],
        "meshes":[{"primitives":[{"attributes":{"POSITION":0,"NORMAL":2},"indices":1}]}],
        "images":[{"mimeType":"image/png","bufferView":2}],
        "buffers":[{"byteLength":size},{"byteLength":72+3*stride,
            "extensions":{(EXT):{"fallback":true}}}],
        "bufferViews":[
            {"buffer":1,"byteLength":72,"extensions":{(EXT):{
                "buffer":0,"byteLength":vertices,"mode":"ATTRIBUTES","count":6,"byteStride":12}}},
            {"buffer":1,"byteOffset":72,"byteLength":3*stride,"extensions":{(EXT):{
                "buffer":0,"byteOffset":start,"byteLength":len,"mode":"TRIANGLES",
                "count":3,"byteStride":stride,"filter":"NONE"}}},
            {"buffer":0,"byteOffset":image,"byteLength":size-image}
        ],
        "accessors":[
            {"bufferView":0,"byteOffset":36,"componentType":5126,"count":3,"type":"VEC3"},
            {"bufferView":1,"componentType":if stride==2 {5123} else {5125},"count":3,"type":"SCALAR"},
            {"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"}]
    });
    bin.resize(bin.len().next_multiple_of(4), 0);
    (doc, bin)
}

#[test]
fn measures_compressed_triangles_with_an_uncompressed_image() {
    for stride in [2, 4] {
        let (doc, bin) = fixture(stride, [0, 1, 2]);
        let file = write(&doc, &bin);
        let parts = part_bounds(file.path()).unwrap();
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].name, "sail");
        assert_eq!(parts[0].min, [-1., 0., 0.]);
        assert_eq!(parts[0].max, [1., 2., 0.]);
    }
}

#[test]
fn decodes_all_attribute_widths_across_block_boundaries() {
    for stride in [4, 8, 12, 16] {
        let data: Vec<u8> = (0..stride * 321).map(|i| i as u8).collect();
        let mut bin = match stride {
            4 => attributes(data.as_chunks::<4>().0),
            8 => attributes(data.as_chunks::<8>().0),
            12 => attributes(data.as_chunks::<12>().0),
            _ => attributes(data.as_chunks::<16>().0),
        };
        let doc = json!({"extensionsRequired":[EXT],
            "buffers":[{"byteLength":bin.len()},{"byteLength":data.len()}],
            "bufferViews":[{"buffer":1,"byteLength":data.len(),"byteStride":stride,
                "extensions":{(EXT):{"buffer":0,"byteLength":bin.len(),
                    "mode":"ATTRIBUTES","byteStride":stride,"count":321}}}]});
        bin.resize(bin.len().next_multiple_of(4), 0);
        let file = write(&doc, &bin);
        let glb = Document::open(file.path()).unwrap();
        assert_eq!(glb.view(0).unwrap(), data);
    }
}

#[test]
fn rejects_bad_streams_and_metadata_before_using_views() {
    let (doc, bin) = fixture(2, [0, 1, 2]);
    let invalid = |d: &Value, bytes: &[u8]| {
        assert!(Document::open(write(d, bytes).path()).is_err(), "{d}");
    };
    for (field, value) in [
        ("count", json!(0)),
        ("count", json!(u64::MAX)),
        ("byteOffset", json!(u64::MAX)),
        ("byteLength", json!(1)),
        ("buffer", json!(1)),
        ("buffer", json!(2)),
        ("mode", json!("INDICES")),
        ("filter", json!("OCTAHEDRAL")),
    ] {
        let mut bad = doc.clone();
        bad["bufferViews"][0]["extensions"][EXT][field] = value;
        invalid(&bad, &bin);
    }
    for (id, field, value) in [
        (0, "byteStride", 8),
        (0, "byteLength", 32),
        (1, "byteOffset", 76),
        (2, "buffer", 1),
    ] {
        let mut bad = doc.clone();
        bad["bufferViews"][id][field] = json!(value);
        invalid(&bad, &bin);
    }
    let mut bad = doc.clone();
    bad["bufferViews"][1]["extensions"][EXT]["count"] = json!(2);
    bad["bufferViews"][1]["byteLength"] = json!(4);
    invalid(&bad, &bin);
    let mut large = doc.clone();
    large["bufferViews"][0]["byteLength"] = json!(360_000_000);
    large["buffers"][1]["byteLength"] = json!(360_000_000);
    large["bufferViews"][0]["extensions"][EXT]["count"] = json!(30_000_000);
    invalid(&large, &bin);
    let mut corrupt = bin.clone();
    corrupt[0] = 0;
    invalid(&doc, &corrupt);
    for value in [65535, 65536] {
        let (narrow, encoded) = fixture(2, [0, 1, value]);
        invalid(&narrow, &encoded);
    }
    let (wide, encoded) = fixture(4, [0, 1, 65536]);
    let glb = Document::open(write(&wide, &encoded).path()).unwrap();
    assert_eq!(glb.accessor(&json!(1)).unwrap().index(2).unwrap(), 65536);
}
