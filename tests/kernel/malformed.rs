use std::{
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

fn invoke(worker: &Path, bytes: &[u8], ok: bool) -> Vec<u8> {
    let mut child = Command::new(worker)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(bytes).unwrap();
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.success(), ok);
    if !ok {
        assert!(out.stdout.is_empty());
    }
    out.stdout
}

pub fn exercise(worker: &Path) {
    // Signed zero, smallest positive subnormal, both signs, one unreferenced outlier.
    let coords = [
        [-0., 0., -2.],
        [0., f32::from_bits(1), 0.],
        [0., 0., 1.],
        [50., 100., 99.],
    ];
    let mut bytes = b"FK01".to_vec();
    for n in [1u32, 4, 1] {
        bytes.extend(n.to_le_bytes());
    }
    for x in coords.into_iter().flatten() {
        bytes.extend(x.to_le_bytes());
    }
    for n in [0u32, 1, 2, 2, 1, 2] {
        bytes.extend(n.to_le_bytes());
    }
    let mut expected = b"FR01".to_vec();
    for n in [
        0x80000000u32,
        0x80000000,
        0x3fffffff,
        0x80000000,
        0x80000001,
        0xbf800000,
    ] {
        expected.extend(n.to_le_bytes());
    }
    expected.extend([0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 1, 0, 0, 0]);
    assert_eq!(invoke(worker, &bytes, true), expected);
    for (offset, word) in [
        (0, 0u32),
        (4, 513),
        (8, 1_000_001),
        (12, 2_000_001),
        (16, f32::NAN.to_bits()),
        (16, f32::INFINITY.to_bits()),
        (64, 4),
        (68, u32::MAX),
        (72, 4),
        (76, 129),
        (80, 0),
        (84, 36_000),
    ] {
        let mut bad = bytes.clone();
        bad[offset..offset + 4].copy_from_slice(&word.to_le_bytes());
        invoke(worker, &bad, false);
    }
    invoke(worker, &bytes[..bytes.len() - 1], false);
    bytes.push(0);
    invoke(worker, &bytes, false);
}
