use super::{required, Fault};
use crate::{
    history::Store,
    project::{self, Action, Snapshot},
    session::Session,
};
use serde_json::{json, Map, Value};
use std::path::Path;

// Project actions act on durable branch heads. Only checkout changes the live
// session, and only init reads its scene. Keep both revision counters distinct.
pub(super) fn run(s: &mut Session, mut args: Map<String, Value>) -> Result<Value, Fault> {
    let dir: String = required(&mut args, "dir")?;
    let path = Path::new(&dir);
    match args.get("action").and_then(Value::as_str) {
        Some("init") if args.len() == 1 => {
            let model = Snapshot {
                scene: s.scene(),
                groups: Default::default(),
            };
            project::validate(&model)?;
            Store::init(path, &model)?;
            Ok(json!({"branch":"main","revision":1}))
        }
        Some("checkout") if args.len() == 2 => {
            let at: String = required(&mut args, "at")?;
            let repo = Store::open(path)?;
            let id = repo.resolve(&at)?;
            let model = repo.read(id)?;
            crate::semantic::validate(&model)?;
            s.load(model.scene)?;
            Ok(json!({"revision":id,"sessionRevision":s.revision,"groups":model.groups}))
        }
        _ => {
            let action: Action = serde_json::from_value(Value::Object(args))?;
            let result = action.run(&Store::open(path)?)?;
            if result.is_array() {
                Ok(json!({"commits":result}))
            } else {
                Ok(result)
            }
        }
    }
}
