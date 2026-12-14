//! IGES 5.3 type 128. A bilinear patch with its last row collapsed to one
//! point covers exactly one triangle. Each part gets a separate IGES level.
use crate::model::{
    math::{cross, sub},
    Mesh,
};
use std::fmt::Write;

pub(super) fn encode(meshes: &[&Mesh]) -> Result<Vec<u8>, String> {
    // One parameter header and six pairs of coordinates per surface. IGES
    // sequence numbers have exactly seven columns, even in the last record.
    let count: usize = meshes.iter().map(|m| m.indices.len() / 3).sum();
    if count * 7 > 9_999_999 {
        return Err("too many faces for seven-digit IGES record numbers".into());
    }
    let max = meshes
        .iter()
        .flat_map(|m| m.positions.iter().flatten())
        .fold(1.0_f64, |v, x| v.max(f64::from(x.abs()) * 1000.));
    let mut text = String::with_capacity((count * 9 + 5) * 81);
    writeln!(text, "{:72}S      1", "Feta triangle surfaces, millimetres").unwrap();
    for (i, line) in [
        "1H,,1H;,4HFeta,10Hmodel.iges,4HFeta,4HFeta,32,38,6,308,15,4HFeta,1.0,2,",
        "2HMM,1,0.1,15H19700101.000000,1.0E-7,",
        &format!("{max:.16E},4HFeta,4HFeta,11,0,15H19700101.000000;"),
    ]
    .iter()
    .enumerate()
    {
        writeln!(text, "{line:72}G{:7}", i + 1).unwrap();
    }
    let mut index = 0;
    for (part, mesh) in meshes.iter().enumerate() {
        for _ in mesh.indices.chunks_exact(3) {
            writeln!(
                text,
                "     128{:8}       0       1{:8}       0       0       000000000D{:7}",
                index * 7 + 1,
                part + 1,
                index * 2 + 1
            )
            .unwrap();
            writeln!(
                text,
                "     128       0       0       7       0                    FACE{:8}D{:7}",
                index + 1,
                index * 2 + 2
            )
            .unwrap();
            index += 1;
        }
    }
    let mut seq = 0;
    for mesh in meshes {
        for tri in mesh.indices.as_chunks::<3>().0 {
            let [a, b, c] = tri.map(|i| mesh.positions[i as usize].map(|v| f64::from(v) * 1000.));
            if cross(sub(b, a), sub(c, a)) == [0.; 3] {
                return Err(format!("part {:?}: degenerate IGES face", mesh.name));
            }
            let directory = seq / 7 * 2 + 1;
            seq += 1;
            // Degrees, flags, two clamped knot vectors and four unit weights.
            let head = "128,1,1,1,1,0,0,1,0,0,0.,0.,1.,1.,0.,0.,1.,1.,1.,1.,1.,1.,";
            writeln!(text, "{head:64} {directory:7}P{seq:7}").unwrap();
            let points = [a, b, c, c];
            for (n, pair) in points.as_flattened().chunks_exact(2).enumerate() {
                seq += 1;
                let end = if n == 5 { "0.,1.,0.,1.;" } else { "" };
                let row = format!("{:.16E},{:.16E},{end}", pair[0], pair[1]);
                writeln!(text, "{row:64} {directory:7}P{seq:7}").unwrap();
            }
        }
    }
    let totals = format!("S      1G      3D{:7}P{seq:7}", 2 * count);
    writeln!(text, "{totals:72}T      1").unwrap();
    Ok(text.into_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fixed_width_records_point_to_corresponding_faces() {
        let m = Mesh {
            name: "quad".into(),
            positions: vec![[0.; 3], [1., 0., 0.], [1., -1., 0.], [0., -1., 0.]],
            indices: vec![0, 1, 2, 0, 2, 3],
            ..Default::default()
        };
        let data = String::from_utf8(encode(&[&m]).unwrap()).unwrap();
        let lines: Vec<_> = data.lines().collect();
        assert!(lines.iter().all(|l| l.len() == 80));
        assert_eq!(lines.len(), 23);
        assert_eq!(&lines[6][8..16], "       8");
        assert_eq!(&lines[15][64..], "       3P      8");
        assert!(lines[22].starts_with("S      1G      3D      4P     14"));
    }
}
