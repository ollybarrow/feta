use std::{fs, path::Path};

pub(super) fn pixels(dir: &Path, file: &str) -> Vec<[u8; 3]> {
    let data = fs::read(dir.join(file)).unwrap();
    let mut reader = png::Decoder::new(&data[..]).read_info().unwrap();
    let mut bytes = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut bytes).unwrap();
    assert_eq!((info.width, info.height), (128, 72));
    bytes
        .chunks_exact(info.color_type.samples())
        .map(|p| [p[0], p[1], p[2]])
        .collect()
}
