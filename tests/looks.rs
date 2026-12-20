use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use std::{fs, path::Path, process::Command};

fn feta(dir: &Path, args: &[&str], ok: bool) -> Value {
    let out = Command::new(env!("CARGO_BIN_EXE_feta"))
        .current_dir(dir)
        .env("FETA_UPDATE_CHECK", "0")
        .args(args)
        .output()
        .unwrap();
    assert_eq!(
        out.status.success(),
        ok,
        "{args:?} {}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(if ok { &out.stdout } else { &out.stderr }).unwrap()
}

#[test]
fn orbit_example_exports_and_lists_in_authored_order() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    fs::write(
        dir.join("radio.json"),
        include_bytes!("../examples/looks/scene.json"),
    )
    .unwrap();
    fs::write(
        dir.join("plan.json"),
        include_bytes!("../examples/looks/looks.json"),
    )
    .unwrap();
    let expected = json!(["Lagoon", "Poppy", "Midnight"]);
    let args = [
        "build",
        "radio.json",
        "--looks",
        "plan.json",
        "--standard",
        "-o",
        "Orbit.glb",
    ];
    let build = feta(dir, &args, true);
    assert_eq!(build["variants"], expected);
    assert_eq!(
        feta(dir, &["looks", "Orbit.glb"], true)["variants"],
        expected
    );
    let bytes = fs::read(dir.join("Orbit.glb")).unwrap();
    let other = [
        "build",
        "radio.json",
        "--standard",
        "--looks",
        "plan.json",
        "-o",
        "other.glb",
    ];
    feta(dir, &other, true);
    assert_eq!(fs::read(dir.join("other.glb")).unwrap(), bytes);
    feta(dir, &args, false);
    let mut pick = [
        "looks",
        "Orbit.glb",
        "--select",
        "lagoon",
        "-o",
        "selected.glb",
    ];
    feta(dir, &pick, false);
    assert!(!dir.join("selected.glb").exists());
    pick[3] = "Lagoon";
    assert_eq!(feta(dir, &pick, true)["selected"], "Lagoon");
    assert_eq!(
        feta(dir, &["looks", "selected.glb"], true)["variants"],
        json!([])
    );
    pick[5] = "Orbit.glb";
    feta(dir, &pick, false);
    assert_eq!(fs::read(dir.join("Orbit.glb")).unwrap(), bytes);
}

#[test]
fn offline_gallery_escapes_names_and_matches_selected_studio_render() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let name = "Blue</script><b>test</b>";
    let scene = json!({"version":1,"name":"Demo","parts":[{
        "name":"Body","color":"#FF4400","shape":{"type":"ellipsoid","radii":[1,0.8,1]}
    }]});
    let plan = json!({"variants":[{"name":name,"changes":[{"parts":["Body"],"color":"#2255FF"}]}]});
    fs::write(dir.join("s.json"), scene.to_string()).unwrap();
    fs::write(dir.join("p.json"), plan.to_string()).unwrap();
    fs::write(dir.join("c.json"), r#"{"toward_camera":[0,0,1]}"#).unwrap();
    feta(
        dir,
        &["build", "s.json", "--looks", "p.json", "-o", "demo.glb"],
        true,
    );
    let mut args = [
        "looks",
        "demo.glb",
        "--gallery",
        "--width",
        "44",
        "--samples",
        "1",
        "--camera",
        "c.json",
        "-o",
        "g.html",
    ];
    feta(dir, &args, true);
    let html = fs::read_to_string(dir.join("g.html")).unwrap();
    assert!(!html.contains(name));
    let contents = html
        .split_once("id=\"gallery-data\">")
        .unwrap()
        .1
        .split_once("</script>")
        .unwrap()
        .0;
    let data: Value = serde_json::from_str(contents).unwrap();
    let images = data["images"].as_array().unwrap();
    assert_eq!(images.len(), 2);
    assert_eq!(images[1]["name"], name);
    assert_ne!(images[0]["png"], images[1]["png"]);
    feta(
        dir,
        &["looks", "demo.glb", "--select", name, "-o", "blue.glb"],
        true,
    );
    feta(
        dir,
        &[
            "render",
            "blue.glb",
            "--size",
            "44x32",
            "--samples",
            "1",
            "--camera",
            "c.json",
            "-o",
            "blue.png",
        ],
        true,
    );
    let png = fs::read(dir.join("blue.png")).unwrap();
    assert_eq!(images[1]["png"], STANDARD.encode(png));
    feta(dir, &args, false);
    args[10] = "invalid.html";
    args[4] = "90000";
    feta(dir, &args, false);
    assert!(!dir.join("invalid.html").exists());
}
