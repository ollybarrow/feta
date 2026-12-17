//! Static review of a proposed or completed change. No plan is executed
//! and file names label outputs only. The graph exists for one request.
mod graph;
mod plans;
mod wiring;

use super::intent;
use crate::{
    model::{valid_name, Scene},
    operations::{tool, Fault},
    session::Session,
};
use graph::{key, Graph};
use serde::Deserialize;
use serde_json::{json, Value};

type Result<T> = std::result::Result<T, Fault>;

pub(super) fn descriptor() -> Value {
    let name = json!({"type":"string","minLength":1,"maxLength":128});
    let names =
        json!({"type":"array","items":name,"uniqueItems":true,"maxItems":1024,"minItems":1});
    let mut d = tool("change_impact",
        "Trace changed parts through supplied mates, parametric constraints, tolerances and harness endpoints. Identify dependent parts, wires, intents and stale output files without executing plans.",
        json!({
            "parts":names,
            "scene":{"type":"object","description":"Optional inline Feta scene instead of the active scene."},
            "plans":{"type":"object","description":"Native plan documents, without tool argument wrappers.",
                "additionalProperties":false,"properties":{
                    "assembly":{"type":"object"},"wiring":{"type":"object"},
                    "parametric":{"type":"object"},"tolerance":{"type":"object"}
                }},
            "links":{"type":"array","maxItems":2048,"description":"A change to part from affects part to.",
                "items":{"type":"object","required":["from","to"],"additionalProperties":false,
                    "properties":{"from":name,"to":name,"reason":name}}},
            "artifacts":{"type":"array","maxItems":512,"description":"Named outputs dependent on parts or wires. Omit both lists for whole-scene files.",
                "items":{"type":"object","required":["name"],"additionalProperties":false,
                    "properties":{"name":name,"parts":names,"wires":names}}},
            "intents":intent::schema()
        }), &["parts"]);
    d["inputSchema"]["examples"] = json!([{
        "scene":{"version":1,"name":"Lamp","parts":[
            {"name":"base","shape":{"type":"box","size":[0.06,0.01,0.06]}},
            {"name":"stem","shape":{"type":"box","size":[0.01,0.08,0.01],"center":[0,0.045,0]}}
        ]},
        "parts":["base"],"links":[{"from":"base","to":"stem","reason":"stem mount"}],
        "artifacts":[{"name":"stem.step","parts":["stem"]}]
    }]);
    d
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Plans {
    assembly: Option<plans::Assembly>,
    parametric: Option<plans::Parametric>,
    tolerance: Option<plans::Tolerance>,
    wiring: Option<wiring::Wiring>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Link {
    from: String,
    to: String,
    reason: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Artifact {
    name: String,
    parts: Option<Vec<String>>,
    wires: Option<Vec<String>>,
}

impl Artifact {
    fn register(self, graph: &mut Graph) -> Result<()> {
        let id = graph.declare("artifact", &self.name)?;
        if self.parts.is_none() && self.wires.is_none() {
            graph.edge("scene", &id, "whole scene")?;
        }
        for (kind, deps) in [("part", self.parts), ("wire", self.wires)] {
            let Some(names) = deps else { continue };
            let mut seen = std::collections::HashSet::new();
            if !(1..=1024).contains(&names.len()) || names.iter().any(|x| !seen.insert(x)) {
                return Err("artifact dependencies must contain 1 to 1024 distinct names".into());
            }
            for name in names {
                graph.edge(&key(kind, &name)?, &id, "artifact dependency")?;
            }
        }
        Ok(())
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    scene: Option<Scene>,
    parts: Vec<String>,
    #[serde(default)]
    plans: Plans,
    #[serde(default)]
    links: Vec<Link>,
    #[serde(default)]
    artifacts: Vec<Artifact>,
    intents: Option<Vec<Value>>,
}

pub(super) fn run(s: &Session, args: Value) -> Result<Value> {
    let req: Request = serde_json::from_value(args)?;
    if !(1..=1024).contains(&req.parts.len()) || req.links.len() > 2048 || req.artifacts.len() > 512
    {
        return Err("expected 1..1024 parts, at most 2048 links and 512 artifacts".into());
    }
    let mut local = Session::default();
    let source = if let Some(scene) = req.scene {
        local.load(scene)?;
        &local
    } else {
        s
    };
    let mut graph = Graph::default();
    for mesh in source.meshes() {
        graph.declare("part", &mesh.name)?;
    }
    let wiring = req.plans.wiring.is_some();
    if let Some(plan) = req.plans.assembly {
        plan.register(&mut graph)?;
    }
    if let Some(plan) = req.plans.parametric {
        plan.register(&mut graph)?;
    }
    if let Some(plan) = req.plans.tolerance {
        plan.register(&mut graph)?;
    }
    if let Some(plan) = req.plans.wiring {
        plan.register(&mut graph)?;
    }
    for link in req.links {
        let reason = link.reason.as_deref().unwrap_or("explicit link");
        if !valid_name(reason) {
            return Err("link reason must be a valid label up to 128 bytes".into());
        }
        graph.edge(&key("part", &link.from)?, &key("part", &link.to)?, reason)?;
    }
    for artifact in req.artifacts {
        artifact.register(&mut graph)?;
    }
    if req.intents.as_ref().is_some_and(Vec::is_empty) {
        return Err("provide at least one intent or omit intents".into());
    }
    let intents = req.intents.unwrap_or_default();
    intent::validate(&intents)?;
    for item in intents {
        let dest = graph.declare("intent", item["id"].as_str().unwrap())?;
        // Another part can move into the line of sight of a named target.
        if matches!(
            item["tool"].as_str(),
            Some("visual_review" | "inspect_views" | "review_design" | "simulate_motion")
        ) {
            graph.edge("scene", &dest, "scene-wide review")?;
        }
        let args = &item["args"];
        if let Some(name) = args["part"].as_str() {
            graph.edge(&key("part", name)?, &dest, "intent measurement")?;
        }
        for requirement in args["requirements"].as_array().into_iter().flatten() {
            for field in ["part", "other"] {
                if let Some(name) = requirement[field].as_str() {
                    graph.edge(&key("part", name)?, &dest, "intent requirement")?;
                }
            }
        }
        match item["parts"].as_array() {
            Some(parts) if !parts.is_empty() => {
                for p in parts {
                    graph.edge(&key("part", p.as_str().unwrap())?, &dest, "intent scope")?;
                }
            }
            _ => graph.edge("scene", &dest, "whole scene")?,
        }
    }
    graph.report(&req.parts, wiring)
}
