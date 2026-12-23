use super::{discover, Extension, Handler};
use crate::operations::{self as ops, tool};
use serde_json::{json, Value};
use std::sync::LazyLock;

pub(super) static EXTRA: LazyLock<Vec<Extension>> = LazyLock::new(|| {
    let mut registered = Vec::new();
    let mut add = |group: &'static str, tools: Vec<Value>, handler: Handler| {
        for schema in tools {
            registered.push(Extension {
                group,
                schema,
                handler,
            });
        }
    };
    add("discovery", vec![tool(
        "discover_tools",
        "Find tools for a task. Search in plain English and read ranked names first. Use summary for group counts, details and limit for matches, or name for a full schema and examples.",
        json!({
            "name":{"type":"string","minLength":1},
            "query":{"type":"string","maxLength":4096,"description":"A task such as take the assembly apart, keywords or a tool name."},
            "mode":{"type":"string","enum":["smart","literal"],"default":"smart","description":"Rank task matches, or require every substring in catalogue order with literal."},
            "group":{"type":"string","description":"A group from the unfiltered result."},
            "summary":{"type":"boolean","description":"Return counts by group without the names."},
            "limit":{"type":"integer","minimum":1,"maximum":100,"description":"Maximum matches in this page. Omit to list all matches."},
            "offset":{"type":"integer","minimum":0,"description":"Skip this many matches. Continue with nextOffset if returned."},
            "probe":{"type":"boolean","description":"Check the configured local Open CASCADE Python environment."},
            "details":{"type":"boolean","description":"Include descriptions, required arguments, read-only hints and matched search terms."}
        }), &[])], discover);

    // Register a module once so its schemas and handler cannot point at
    // different implementations. Order is observable in literal search.
    macro_rules! register {
        ($group:literal, $module:path) => {{
            use $module as provider;
            add($group, provider::descriptors(), provider::run);
        }};
    }
    register!("spatial", ops::spatial);
    register!("structural", ops::structural);
    register!("cad", crate::cad::tools);
    register!("agents", ops::intelligence);
    register!("agents", ops::project_memory);
    register!("scene", ops::units);
    register!("optimisation", ops::variants);
    register!("delivery", ops::delivery);
    register!("fabrication", ops::fabrication);
    register!("agents", ops::workflows);
    register!("components", ops::components);
    register!("profiles", ops::profiles);
    register!("construction", ops::construction);
    register!("electrical", ops::electrical);
    register!("mechanics", ops::mechanical);
    register!("modelling", ops::modelling);
    register!("print_design", ops::print_design);
    register!("feedback", ops::feedback);
    register!("physics", ops::physics);
    register!("production", ops::production);
    register!("vision", ops::vision);
    register!("coordination", ops::coordination);
    register!("part_library", ops::part_library);
    register!("design", ops::design);
    register!("disassembly", ops::disassembly);
    register!("agents", ops::assist);
    register!("delivery", ops::video);
    register!("motion", ops::motion_path);
    register!("motion", ops::motion_review);
    register!("motion", ops::motion_coordination);
    register!("motion", ops::motion_envelope);
    register!("motion", ops::solve_motion);
    register!("motion", ops::joint_path);
    register!("delivery", ops::surface_error);
    register!("delivery", ops::verify_surfaces);
    register!("modelling", ops::fit_surface);
    register!("modelling", ops::extrude_profile);
    register!("modelling", ops::modelling::registration);
    register!("modelling", ops::modelling::recipe);
    register!("modelling", ops::revolve_profile);
    register!("modelling", ops::sweep_tube);
    registered
});
