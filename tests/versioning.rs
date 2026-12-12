#[path = "versioning/portability.rs"]
mod portability;

use serde_json::{json, Value};
use std::{fs, process::Command};
use tempfile::TempDir;

struct Project(TempDir);

fn block(name: &str, x: f64) -> Value {
    json!({"name": name, "color":"#202020",
           "shape":{"type":"box","center":[x,0,0],"size":[0.2,0.2,0.2]}})
}

fn paint(select: &str, color: &str) -> Value {
    json!({"op":"paint", "select":select, "color":color})
}

impl Project {
    fn new() -> Self {
        let project = Self(tempfile::tempdir().unwrap());
        let parts = [block("arm", 1.), block("fan.hub", 2.), block("fan.fin", 3.)];
        let scene = json!({"version":1, "name":"Fixture", "parts":parts});
        fs::write(project.file("original.json"), scene.to_string()).unwrap();
        project.run(&["init", "original.json", "-o", "design"]);
        assert_eq!(project.branches(), json!({"main":1}));
        project
    }

    fn file(&self, path: &str) -> std::path::PathBuf {
        self.0.path().join(path)
    }

    fn invoke(&self, args: &[&str], ok: bool) -> Value {
        let out = Command::new(env!("CARGO_BIN_EXE_feta"))
            .current_dir(self.0.path())
            .args(args)
            .output()
            .unwrap();
        assert_eq!(out.status.success(), ok, "{args:?}: {out:?}");
        serde_json::from_slice(if ok { &out.stdout } else { &out.stderr }).unwrap()
    }

    fn run(&self, args: &[&str]) -> Value {
        self.invoke(args, true)
    }

    fn branches(&self) -> Value {
        self.run(&["branches", "design"])
    }

    fn scene(&self, reference: &str) -> Value {
        let file = format!("{reference}.json");
        self.run(&["export", "design", reference, "-o", &file]);
        let scene = fs::read(self.file(&file)).unwrap();
        fs::remove_file(self.file(&file)).unwrap();
        serde_json::from_slice(&scene).unwrap()
    }

    fn edit(&self, branch: &str, ops: Value, ok: bool) {
        let refs = self.branches();
        let patch = json!({"base":refs[branch], "message":"Change fixture", "ops":ops});
        fs::write(self.file("edit.json"), patch.to_string()).unwrap();
        self.invoke(&["edit", "design", branch, "edit.json"], ok);
        if !ok {
            assert_eq!(self.branches(), refs);
        }
    }
}

#[test]
fn branch_and_restore_preserve_the_source_order_geometry_and_packed_bytes() {
    let p = Project::new();
    p.run(&["build", "original.json", "-o", "original.glb"]);
    p.run(&["branch", "design", "variant"]);
    p.edit(
        "variant",
        json!([
            {"op":"group","id":"fan","role":"rotor","members":["fan.*"]},
            {"op":"transform","select":"role:rotor","offset":[0,1,0]},
            {"op":"remove","select":"arm"},
            {"op":"put","part":block("brace", 4.)}
        ]),
        true,
    );
    let view = p.run(&["show", "design", "variant", "@fan"]);
    assert_eq!(view["parts"], 2);
    for m in view["meshes"].as_array().unwrap() {
        assert!(m["name"].as_str().unwrap().starts_with("fan."));
    }
    let ymin = view["bounds"]["min"][1].as_f64().unwrap();
    assert!((ymin - 0.9).abs() < 1e-5);
    let before = p.scene("main");
    let variant = p.scene("variant");
    for i in 0..2 {
        let mut moved = before["parts"][i + 1].clone();
        moved["shape"]["center"][1] = json!(1.0);
        assert_eq!(variant["parts"][i], moved);
    }
    let diff = p.run(&["diff", "design", "main", "variant"]);
    assert_eq!(diff["added"], json!(["brace"]));
    assert_eq!(diff["removed"], json!(["arm"]));
    assert_eq!(diff["groups"]["added"], json!(["fan"]));
    assert_eq!(diff["changed"], json!(["fan.fin", "fan.hub"]));
    assert_eq!(diff["geometry"], diff["changed"]);
    assert_eq!(diff["appearance"], json!([]));
    assert_eq!(diff["unchanged"], 0);
    let old = p.branches()["variant"].to_string();
    p.run(&["restore", "design", "variant", "1"]);
    assert_eq!(p.scene("variant"), before);
    assert_eq!(p.scene(&old), variant);
    assert_eq!(p.branches()["main"], 1);
    let log = p.run(&["log", "design", "variant"]);
    assert_eq!(log.as_array().unwrap().len(), 3);
    for reference in ["main", "variant"] {
        let file = format!("{reference}.glb");
        p.run(&["export", "design", reference, "-o", &file]);
        assert_eq!(
            fs::read(p.file(&file)).unwrap(),
            fs::read(p.file("original.glb")).unwrap()
        );
    }
}

#[test]
fn rejected_patches_leave_the_branch_and_locked_parts_intact() {
    let p = Project::new();
    p.edit(
        "main",
        json!([
            {"op":"group","id":"motor","role":"drive","members":["fan.*"],"locked":true}
        ]),
        true,
    );
    let rev = p.branches();
    let stale = json!({"base":1,"message":"Stale","ops":[paint("arm", "#ff0000")]});
    fs::write(p.file("old.json"), stale.to_string()).unwrap();
    p.invoke(&["edit", "design", "main", "old.json"], false);
    assert_eq!(rev, p.branches());
    p.edit(
        "main",
        json!([paint("arm", "#00ff00"), paint("fan.fin", "#ff0000")]),
        false,
    );
    let mut invalid = block("strut", 3.);
    invalid["shape"]["size"][0] = json!(-1);
    p.edit("main", json!([{"op":"put","part":invalid}]), false);
    assert_eq!(p.scene("main"), p.scene("1"));
    p.run(&["branch", "design", "old", "--from", "1"]);
    p.edit("old", json!([paint("fan.hub", "#ff0000")]), true);
    p.invoke(&["merge", "design", "main", "old"], false);
    assert_eq!(rev["main"], p.branches()["main"]);
}

#[test]
fn selective_merge_leaves_the_other_source_changes_available_for_full_merge() {
    let p = Project::new();
    p.run(&["branch", "design", "paint"]);
    p.edit(
        "paint",
        json!([
            {"op":"group","id":"trim","role":"details","members":["fan.fin"]},
            paint("@trim","#FF0000"),paint("fan.hub","#00FF00")
        ]),
        true,
    );
    p.edit("main", json!([paint("arm", "#0000FF")]), true);
    p.run(&["merge", "design", "main", "paint", "--select", "@trim"]);
    let diff = p.run(&["diff", "design", "1", "main"]);
    assert_eq!(diff["changed"], json!(["arm", "fan.fin"]));
    assert_eq!(diff["geometry"], json!([]));
    assert_eq!(diff["appearance"], diff["changed"]);
    assert_eq!(p.scene("main")["parts"][1]["color"], "#202020");
    p.run(&["merge", "design", "main", "paint"]);
    let scene = p.scene("main");
    for (i, color) in ["#0000FF", "#00FF00", "#FF0000"].iter().enumerate() {
        assert_eq!(scene["parts"][i]["color"], *color);
    }
    let log = p.run(&["log", "design", "main"]);
    assert_eq!(log[0]["parents"].as_array().unwrap().len(), 2);
}

#[test]
fn conflicting_delete_and_edit_do_not_merge_even_disjoint_parts() {
    let p = Project::new();
    p.run(&["branch", "design", "cut"]);
    p.edit(
        "cut",
        json!([{"op":"remove","select":"fan.fin"},paint("arm","#00ff00")]),
        true,
    );
    p.edit("main", json!([paint("fan.fin", "#ff0000")]), true);
    let refs = p.branches();
    let scene = p.scene("main");
    p.invoke(&["merge", "design", "main", "cut"], false);
    assert_eq!(p.branches(), refs);
    assert_eq!(p.scene("main"), scene);
}
