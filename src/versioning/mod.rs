//! CLI for local model history. A reference is a branch name or stable revision.
pub(crate) mod files;
use feta::{history::Store, operations::Fault, project};
use serde_json::{json, Value};
use std::path::Path;

pub const COMMANDS: &[&str] = &[
    "init", "branch", "branches", "edit", "show", "log", "diff", "merge", "restore", "export",
    "history",
];

const HELP: &str = r#"feta init SCENE.json -o NEW_DIR
feta branches DIR
feta branch DIR NAME [--from REF]
feta show DIR REF [SELECTOR]
feta edit DIR BRANCH PATCH.json
feta diff DIR FROM TO
feta merge DIR TARGET SOURCE [--select SELECTOR]
feta restore DIR BRANCH REF
feta log DIR REF
feta export DIR REF [--standard | --snapshot] -o NEW_FILE
REF is a branch or decimal revision. SELECTOR is a name, prefix*, @group or role:ROLE.
Use .glb for Packed or --standard GLB, .json for a scene, --snapshot for scene and groups.
Geometry and drawing formats include STEP, STL, OBJ, IGES, 3MF, PLY, USDZ, FBX, DXF, PDF and SVG."#;

pub fn run(cmd: &str, args: &[String]) -> Result<Value, Fault> {
    if cmd == "history" && args.is_empty() {
        return Ok(json!({"usage":HELP, "patch": {
            "base":1,"message":"Example edit","ops":[
              {"op":"group","id":"wheels","role":"wheel","members":["rim.*"],"locked":false},
              {"op":"transform","select":"@wheels","offset":[0,0.1,0],"scale":1,"pivot":[0,0,0]},
              {"op":"paint","select":"role:wheel","color":"#276065"}
            ]}, "operations":["group","ungroup","paint","transform","put","remove","rename"]}));
    }
    if let ("init", [input, flag, output]) = (cmd, args) {
        if flag != "-o" {
            return Err(HELP.into());
        }
        let initial = files::initial(input)?;
        project::validate(&initial)?;
        Store::init(Path::new(output), &initial)?;
        return Ok(json!({"branch":"main","revision":1,"parts":initial.scene.parts.len()}));
    }
    let (dir, rest) = args.split_first().ok_or(HELP)?;
    let store = Store::open(Path::new(dir))?;

    use project::Action::*;
    let action = match (cmd, rest) {
        ("branches", []) => Branches {},
        ("log", [at]) => Log { at: at.clone() },
        ("branch", [branch, flags @ ..]) => Branch {
            branch: branch.clone(),
            from: flag_arg(flags, "--from")?,
        },
        ("edit", [branch, path]) => Edit {
            branch: branch.clone(),
            patch: files::patch(path)?,
        },
        ("show", [at, rest @ ..]) if rest.len() <= 1 => Show {
            at: at.clone(),
            select: rest.first().cloned(),
        },
        ("diff", [from, to]) => Diff {
            from: from.clone(),
            to: to.clone(),
        },
        ("merge", [branch, from, flags @ ..]) => Merge {
            branch: branch.clone(),
            from: from.clone(),
            select: flag_arg(flags, "--select")?,
        },
        ("restore", [branch, from]) => Restore {
            branch: branch.clone(),
            from: from.clone(),
        },
        ("export", [r, flags @ .., flag, path]) if flag == "-o" => {
            let rev = store.resolve(r)?;
            return files::export(&store.read(rev)?, rev, flags, path);
        }
        _ => return Err(HELP.into()),
    };
    Ok(action.run(&store)?)
}

fn flag_arg(flags: &[String], name: &str) -> Result<Option<String>, Fault> {
    match flags {
        [] => Ok(None),
        [flag, value] if flag == name => Ok(Some(value.clone())),
        _ => Err(HELP.into()),
    }
}
