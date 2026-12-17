//! Construct the same checks for baseline, candidate and replay. Only the
//! original scene may fit the camera. No candidate may substitute geometry.
use super::{Fault, Request, Session};
use crate::operations::assist::{checks, intent};
use serde_json::{json, Value};

pub(super) struct Constraints {
    all: Value,
    explicit: usize,
    intents: Option<Value>,
}

impl Constraints {
    pub fn new(s: &Session, req: &mut Request) -> Result<Self, Fault> {
        let mut visual = req.visual.take();
        let fields = visual.as_object_mut().ok_or("expected a visual object")?;
        if fields.keys().any(|key| {
            !matches!(
                key.as_str(),
                "view"
                    | "size"
                    | "target"
                    | "frameWidthM"
                    | "requiredParts"
                    | "minVisibleFraction"
                    | "minVisiblePixels"
                    | "minEdgeContrast"
                    | "reference"
            )
        }) {
            return Err(
                "visual accepts only camera settings, requirements and an aligned reference".into(),
            );
        }
        if !fields
            .get("requiredParts")
            .and_then(Value::as_array)
            .is_some_and(|v| (1..=16).contains(&v.len()))
        {
            return Err("visual.requiredParts must specify 1 to 16 visible parts".into());
        }
        visual["images"] = json!(false);
        visual["compact"] = json!(false);
        let mut all = vec![json!({"id":"visibility","tool":"visual_review","args":visual})];
        all.append(&mut req.checks);
        let explicit = all.len();
        if let Some(intents) = &req.intents {
            intent::require_parts(s, intents)?;
            let guards = intent::guards(intents)?;
            all.extend(
                guards
                    .as_array()
                    .ok_or("expected intent checks")?
                    .iter()
                    .cloned(),
            );
        }
        Ok(Self {
            all: Value::Array(all),
            explicit,
            intents: req.intents.take(),
        })
    }

    pub fn evaluate(&self, s: &Session) -> Result<Vec<Value>, Fault> {
        checks::evaluate(s, &self.all)
    }

    pub fn lock_frame(&mut self, result: &Value) -> Result<Value, Fault> {
        let Some(review) = result.get("result") else {
            let message = result["error"]["message"]
                .as_str()
                .unwrap_or("unable to run visual check");
            return Err(format!("visual_review: {message}").into());
        };
        let mut frame = json!({});
        for key in ["target", "frameWidthM", "view", "size"] {
            frame[key] = review[key].clone();
            self.all[0]["args"][key] = review[key].clone();
        }
        Ok(frame)
    }

    pub fn transaction(&self, revision: u64, step: Value) -> Result<Value, Fault> {
        let explicit = &self.all.as_array().unwrap()[..self.explicit];
        let mut args = json!({"ifRevision":revision,"steps":[step],"checks":explicit});
        // Search needs every part to inspect secondary blockers. The final
        // guard can omit unrelated part rows without changing the checks.
        args["checks"][0]["args"]["compact"] = json!(true);
        if let Some(intents) = &self.intents {
            args["intents"] = intents.clone();
        }
        if serde_json::to_vec(&args)?.len() > crate::protocol::MAX_INPUT - 1024 {
            return Err("repair exceeds the transaction request size limit".into());
        }
        Ok(json!({"op":"transaction","args":args}))
    }
}
