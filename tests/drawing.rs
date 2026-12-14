use std::{fs, path::Path, process::Command};

fn invoke(dir: &Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_feta"))
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}

fn scene() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    fs::write(tmp.path().join("plate.json"),r#"{"name":"block","version":1,"parts":[{"name":"case","shape":{"type":"box","size":[1,0.5,0.25],"center":[2,0,0]}}]}"#).unwrap();
    tmp
}

#[test]
fn dimensioned_sheets_cover_all_views_in_all_formats() {
    let tmp = scene();
    let dir = tmp.path();
    for name in ["sheet.svg", "sheet.pdf", "sheet.dxf"] {
        let out = invoke(dir, &["draw", "plate.json", "-o", name]);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let file = fs::read_to_string(dir.join(name)).unwrap();
        for label in ["FRONT", "SIDE", "TOP", "1000 mm", "500 mm", "250 mm"] {
            assert!(file.contains(label), "{name} missing {label}");
        }
        match name {
            "sheet.pdf" => {
                assert!(file.starts_with("%PDF-"));
                let pos: usize = file
                    .split("startxref\n")
                    .nth(1)
                    .unwrap()
                    .lines()
                    .next()
                    .unwrap()
                    .parse()
                    .unwrap();
                assert!(file[pos..].starts_with("xref\n"));
            }
            "sheet.svg" => assert!(file.contains(r#"width="420mm" height="297mm""#)),
            _ => assert!(file.contains("\nTEXT\n")),
        }
    }
}

#[test]
fn dxf_preserves_world_mm_and_keeps_annotations_out_of_the_cut() {
    let tmp = scene();
    let dir = tmp.path();
    let out = invoke(
        dir,
        &["draw", "plate.json", "--section-mm", "0", "-o", "cut.dxf"],
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let file = fs::read_to_string(dir.join("cut.dxf")).unwrap();
    assert!(file.contains("$INSUNITS\n70\n4\n"));
    assert!(!file.contains("\nTEXT\n"));
    assert_eq!(file.matches("\nLINE\n").count(), 4);
    for coordinate in ["1500", "2500", "250", "-250"] {
        assert!(file.contains(&format!("\n{coordinate}\n")));
    }
    assert!(invoke(dir, &["build", "plate.json", "-o", "front.dxf"])
        .status
        .success());
    // A box's front and centre cut have exactly the same perimeter.
    let front = fs::read_to_string(dir.join("front.dxf")).unwrap();
    assert_eq!(front.matches("\nLINE\n").count(), 4);
    assert!(!front.contains("\nTEXT\n"));
    assert!(!invoke(dir, &["draw", "plate.json", "-o", "cut.dxf"])
        .status
        .success());
    assert_eq!(fs::read_to_string(dir.join("cut.dxf")).unwrap(), file);
}

#[test]
fn rejects_missing_cuts_and_ambiguous_or_invalid_settings() {
    let tmp = scene();
    let dir = tmp.path();
    for flags in [
        &["--section-mm", "200"][..],
        &["--section-mm", "NaN"],
        &["--view", "sheet", "--section-mm", "1"],
        &["--view", "rear"],
    ] {
        let mut args = vec!["draw", "plate.json"];
        args.extend_from_slice(flags);
        args.extend(["-o", "bad.svg"]);
        assert!(!invoke(dir, &args).status.success());
        assert!(!dir.join("bad.svg").exists());
    }
}
