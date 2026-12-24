// Verify the generated PDF marks independently of the metadata. These two
// A4 sheets must join across a bore placed exactly on the seam.
use super::*;

#[test]
fn printed_marks_keep_their_pitch_across_a_seam() {
    let mut shape = panel("xy");
    shape["profile"] = json!({"type":"rectangle","size":[440,80]});
    shape["holes"] =
        json!([-194, 0, 186].map(|x| { json!({"type":"circle","center":[x,10],"radius":3.2}) }));
    let mut session = load(shape);
    let mut filenames = vec![];
    for reverse in [false, true] {
        let args = json!({"part":"Rail","reverse":reverse});
        let report = run(&mut session, TOOL, args).unwrap();
        filenames.push(report["filename"].clone());
        let bytes = STANDARD
            .decode(report["dataBase64"].as_str().unwrap())
            .unwrap();
        let pdf = std::str::from_utf8(&bytes).unwrap();
        let pages: Vec<_> = pdf.split("\nstream\n").skip(1).collect();
        assert_eq!(pages.len(), 2);
        assert_eq!(pdf.matches("REV 1").count(), 2);
        assert_eq!(pdf.contains("MIRRORED"), reverse);
        assert_eq!(
            pdf.matches("/MediaBox [0 0 841.889764 595.275591]").count(),
            2
        );
        let mut visible = vec![];
        for (i, page) in pages.into_iter().enumerate() {
            let [sx, _, _, sy, _, _, _]: [&str; 7] = page
                .lines()
                .next()
                .unwrap()
                .split_whitespace()
                .collect::<Vec<_>>()
                .try_into()
                .unwrap();
            for scale in [sx, sy] {
                close(scale.parse::<f64>().unwrap() * 25.4 / 72., 1.);
            }
            let (_, marks) = page.split_once("RG 0.16 w\n").unwrap();
            let mut strokes = marks.lines().take_while(|line| *line != "S");
            while let Some(first) = strokes.next() {
                let [x1, y1, x2, y2] = segment(first);
                let [x3, y3, x4, y4] = segment(strokes.next().unwrap());
                let x = (x1 + x2) / 2.;
                close(x, x3);
                close(x, x4);
                close(y1, y2);
                close(y1, (y3 + y4) / 2.);
                close(y1, 115.);
                if (14.0..283.).contains(&x) {
                    visible.push(x - 20. + 257. * i as f64 - 257.);
                }
            }
        }
        visible.sort_by(f64::total_cmp);
        let target = if reverse {
            [-186., 0., 0., 194.]
        } else {
            [-194., 0., 0., 186.]
        };
        assert_eq!(visible.len(), target.len());
        for (mark, known) in visible.into_iter().zip(target) {
            close(mark, known);
        }
    }
    assert_ne!(filenames[0], filenames[1]);
}

fn segment(line: &str) -> [f64; 4] {
    let parts: Vec<_> = line.split_whitespace().collect();
    assert_eq!((parts[2], parts[5]), ("m", "l"));
    [0, 1, 3, 4].map(|i| parts[i].parse().unwrap())
}
