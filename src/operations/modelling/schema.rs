use super::super::tool;
use serde_json::{json, Value};

pub(in crate::operations) fn descriptors() -> Vec<Value> {
    let name = json!({"type":"string","minLength":1,"maxLength":128});
    let vector = json!({"type":"array","items":{"type":"number"},"minItems":3,"maxItems":3});
    let axis = json!({"type":"string","enum":["x","y","z"]});
    let length = json!({"type":"number","exclusiveMinimum":0});
    let size = json!({"type":"array","items":length,"minItems":3,"maxItems":3});
    let gap = json!({"type":"number","minimum":0,"default":0});
    let number = json!({"type":"number"});
    let count = json!({"type":"integer","minimum":2,"maximum":512,"description":"Total number of instances including the original."});
    let pivot = json!({"description":"Pivot in metres, defaults to the selection bounds centre.",
        "type":"array","items":number,"minItems":3,"maxItems":3});
    let parts = json!({"type":"array","items":name,"minItems":1,"maxItems":512,"uniqueItems":true,
        "description":"Ordered, exact part names. Defaults to all in scene order when optional."});
    let color = json!({"type":"string","pattern":"^#[0-9A-Fa-f]{6}$"});
    let scene = json!({"type":"object","required":["name","version","parts"],
        "description":"Editable Feta scene in metres. Omit to use the session."});
    let fixture = json!({"version":1,"name":"Fixture","parts":[
        {"name":"base","shape":{"type":"box","size":[0.12,0.01,0.06]}},
        {"name":"cap","shape":{"type":"box","size":[0.04,0.01,0.03],"center":[0,0.02,0]}},
        {"name":"pin","color":"#668899","shape":{"type":"box","size":[0.01,0.04,0.01],"center":[0.09,0.02,0]}}
    ]});
    let mut tools = Vec::new();
    let mut add =
        |op: &str, desc: &str, mut props: Value, required: &[&str], mut example: Value| {
            props["scene"] = scene.clone();
            example["scene"] = fixture.clone();
            if op == "scene_deduplicate" {
                let mut duplicate = fixture["parts"][1].clone();
                duplicate["name"] = json!("duplicate");
                let stock = example["scene"]["parts"].as_array_mut().unwrap();
                stock.push(duplicate);
            }
            let detail = format!("{desc} Return a scene for load without changing the session.");
            let mut descriptor = tool(op, &detail, props, required);
            descriptor["inputSchema"]["examples"] = json!([example]);
            tools.push(descriptor);
        };
    add(
        "scene_translate",
        "Move a selection by a world offset in metres.",
        json!({"parts":parts,"offset":vector}),
        &["offset"],
        json!({"parts":["cap"],"offset":[0,0.01,0]}),
    );
    add("scene_rotate", "Rotate around a nonzero direction vector by right-handed degrees. May bake shapes into meshes.",
        json!({"parts":parts,"direction":vector,"degrees":number,"pivot":pivot}), &["direction","degrees"],
        json!({"parts":["cap"],"direction":[0,1,0],"degrees":45}));
    add(
        "scene_scale",
        "Uniformly scale an assembly around a pivot, preserving native shapes.",
        json!({"parts":parts,"factor":length,"pivot":pivot}),
        &["factor"],
        json!({"parts":["pin"],"factor":1.2}),
    );
    add("scene_mirror", "Reflect across an axis plane in metres. Specify copyPrefix to keep the originals. May bake shapes into meshes.",
        json!({"parts":parts,"axis":axis,"plane":number,"copyPrefix":name}), &["axis","plane"],
        json!({"parts":["pin"],"axis":"x","plane":0,"copyPrefix":"left_"}));
    add("scene_fit_box", "Uniformly fit and centre a selection inside a target box in metres. Default target centre is the origin.",
        json!({"parts":parts,"size":size,"center":vector}), &["size"],
        json!({"size":[0.3,0.12,0.2]}));
    add("scene_extend", "Lengthen or shorten one headed lathe shank from its seat, profile extrusion from its sketch, or box from fixedFace. Preserve native geometry and check Packed GLB within 0.05 mm.",
        json!({"parts":{"type":"array","items":name,"minItems":1,"maxItems":1},
            "byMm":{"type":"number","description":"Nonzero length change in millimetres. Negative shortens."},
            "fixedFace":{"type":"string","enum":["-x","+x","-y","+y","-z","+z"],"description":"Required for boxes only. Outward face to keep fixed."}}),
        &["parts","byMm"], json!({"parts":["pin"],"byMm":5,"fixedFace":"-y"}));
    add("scene_resize", "Stretch a selection to exact XYZ bounding dimensions in metres around its centre. May bake shapes into meshes.",
        json!({"parts":parts,"size":size}), &["size"],
        json!({"parts":["base"],"size":[0.2,0.01,0.08]}));
    add(
        "scene_align",
        "Align individual bounding marks on an axis to a coordinate in metres.",
        json!({"parts":parts,"axis":axis,"mark":{"type":"string","enum":["min","center","max"]},"at":number}),
        &["axis", "mark", "at"],
        json!({"axis":"y","mark":"min","at":0}),
    );
    add("scene_place", "Place a group anchor at a point in metres. Anchor is a fraction of each span, default [0.5,0.5,0.5].",
        json!({"parts":parts,"target":vector,"anchor":{"type":"array","items":{"type":"number","minimum":0,"maximum":1},"minItems":3,"maxItems":3}}), &["target"],
        json!({"parts":["base","cap"],"target":[0,0,0],"anchor":[0.5,0,0.5]}));
    add(
        "scene_mate",
        "Centre a group against a stationary part's bounding face with an optional gap in metres.",
        json!({"parts":parts,"reference":name,"axis":axis,"side":{"type":"string","enum":["min","max"]},"gap":gap}),
        &["parts", "reference", "axis", "side"],
        json!({"parts":["cap"],"reference":"base","axis":"y","side":"max"}),
    );
    add("scene_distribute", "Space at least three centres evenly on an axis. For equal surface gaps use spacing=surface with 3–12 named parts with room to separate on the axis (32,000 triangles total). Keeps the outer parts fixed and reports adjacent minima in mm.",
        json!({"parts":parts,"axis":axis,"spacing":{"type":"string","enum":["center","surface"],"default":"center"}}),
        &["axis"], json!({"axis":"x"}));
    add("scene_stack", "Stack parts in selection order from a starting coordinate with uniform face gaps in metres.",
        json!({"parts":parts,"axis":axis,"start":number,"gap":gap}), &["axis","start"],
        json!({"parts":["base","cap","pin"],"axis":"y","start":0,"gap":0.002}));
    add(
        "scene_snap",
        "Snap individual centres to an XYZ grid in metres relative to an optional origin.",
        json!({"parts":parts,"spacing":size,"origin":vector}),
        &["spacing"],
        json!({"spacing":[0.02,0.015,0.02]}),
    );
    add("scene_pack", "Pack upright bounding boxes onto an XZ bed [width,depth] in metres using descending-depth shelves. Origin is the low bed corner.",
        json!({"parts":parts,"bed":{"type":"array","items":length,"minItems":2,"maxItems":2},"gap":gap,"origin":vector}), &["bed"],
        json!({"bed":[0.2,0.15],"gap":0.002}));
    add("scene_explode", "Multiply the vector from the pivot to each part centre by factor while keeping part sizes fixed.",
        json!({"parts":parts,"factor":length,"pivot":pivot}), &["factor"],
        json!({"factor":2}));
    add("scene_drop", "Lower a group along Y onto the highest bounding box below with overlapping XZ footprint or a floor at Y=0 by default.",
        json!({"parts":parts,"floor":number}), &["parts"],
        json!({"parts":["cap"]}));
    add(
        "scene_clone",
        "Duplicate a selection with a name prefix and an optional translation in metres.",
        json!({"parts":parts,"prefix":name,"offset":vector}),
        &["prefix"],
        json!({"parts":["cap"],"prefix":"spare_","offset":[0.05,0,0]}),
    );
    add("scene_linear_array", "Repeat a selection at successive offsets in metres. Copies are named name_2, name_3 and so on.",
        json!({"parts":parts,"count":count,"step":vector}), &["count","step"],
        json!({"parts":["pin"],"count":3,"step":[0,0,0.02]}));
    add("scene_radial_array", "Rotate copies at equal angles around a full circle about a world pivot and direction. May bake shapes into meshes.",
        json!({"parts":parts,"count":count,"pivot":vector,"direction":vector}), &["count","pivot","direction"],
        json!({"parts":["pin"],"count":4,"pivot":[0,0,0],"direction":[0,1,0]}));
    add("scene_grid_array", "Repeat parts over a rectangular or skew grid defined by two independent step vectors in metres.",
        json!({"parts":parts,"rows":count,"columns":count,"rowStep":vector,"columnStep":vector}), &["rows","columns","rowStep","columnStep"],
        json!({"parts":["pin"],"rows":3,"columns":2,"rowStep":[0,0,0.02],"columnStep":[0.02,0,0]}));
    add("scene_path_array", "Place group centres at equal arc lengths along an open polyline in metres, moving the original to the first point. Orientation stays fixed.",
        json!({"parts":parts,"count":count,"points":{"type":"array","items":vector,"minItems":2,"maxItems":512}}), &["count","points"],
        json!({"parts":["pin"],"count":5,"points":[[0,0.04,0],[0.04,0.04,0],[0.04,0.04,0.04]]}));
    add(
        "scene_rename",
        "Rename parts simultaneously using an old-to-new map. Name swaps are allowed.",
        json!({"names":{"type":"object","additionalProperties":name,"minProperties":1}}),
        &["names"],
        json!({"names":{"cap":"cover","pin":"peg"}}),
    );
    add(
        "scene_reorder",
        "Move listed names to the front in order, retaining relative order of the others.",
        json!({"parts":parts}),
        &["parts"],
        json!({"parts":["pin","cap"]}),
    );
    add(
        "scene_extract",
        "Split named parts into a new scene, also returning the unselected remainder.",
        json!({"parts":parts,"name":name}),
        &["parts", "name"],
        json!({"name":"hardware","parts":["pin"]}),
    );
    add(
        "scene_merge",
        "Import parts from another editable scene with optional name prefix and offset in metres.",
        json!({"other":{"type":"object","required":["name","version","parts"]},"prefix":name,"offset":vector}),
        &["other"],
        json!({"other":{"name":"tools","version":1,"parts":[{"name":"pad","shape":{"type":"box","size":[0.03,0.01,0.03]}}]},"offset":[0,-0.01,0]}),
    );
    add("scene_filter", "Keep parts by name substring, shape type or minimum longest span in metres. Supply at least one condition. All conditions must match unless inverted.",
        json!({"contains":name,"shape":{"type":"string","enum":["box","ellipsoid","mesh","mesh_buffer","loft","lathe","section_loft","radial_pattern","spline_surface","spline_panel","profile_extrusion"]},"minSpan":length,"invert":{"type":"boolean"}}),
        &[], json!({"minSpan":0.05}));
    add("scene_deduplicate", "Remove coincident duplicates with identical editable shape, authored material and colour, keeping the first in scene order.",
        json!({"parts":parts}), &[], json!({}));
    add("scene_bake", "Tessellate parts into editable indexed meshes with normals and authored vertex attributes.",
        json!({"parts":parts}), &[], json!({"parts":["cap"]}));
    add("scene_join", "Concatenate two or more parts with matching finishes and attributes into one indexed mesh without welding or boolean union.",
        json!({"parts":parts,"name":name}), &["parts","name"],
        json!({"parts":["base","cap"],"name":"housing"}));
    add(
        "scene_envelope",
        "Add a bounding box around a selection with optional per-face padding in metres.",
        json!({"parts":parts,"name":name,"padding":gap}),
        &["name"],
        json!({"name":"keepout","padding":0.002}),
    );
    add("scene_material", "Replace authored surface settings with a Feta material object and optionally override #RRGGBB colour. Use {} for defaults.",
        json!({"parts":parts,"material":{"type":"object","description":"Feta surface. Supports preset, detail, metallic, roughness, clearcoat, clearcoat_roughness, opacity and texture fields."},"color":color}), &["material"],
        json!({"parts":["pin"],"material":{"metallic":0.9,"roughness":0.2},"color":"#D0D5D8"}));
    add(
        "scene_transfer_finish",
        "Copy the authored colour and complete surface from a reference part to other parts.",
        json!({"parts":parts,"reference":name}),
        &["parts", "reference"],
        json!({"parts":["cap"],"reference":"pin"}),
    );
    add("scene_gradient", "Interpolate #RRGGBB colours in sRGB by part centre along an axis between the outer centres.",
        json!({"parts":parts,"axis":axis,"from":color,"to":color}), &["axis","from","to"],
        json!({"axis":"x","from":"#001133","to":"#55BBFF"}));
    tools.push(super::clearance::descriptor(&name, &scene));
    tools.push(super::transfer::descriptor(&name, &scene));
    tools.extend(super::opening::descriptors(&name, &scene));
    tools.push(super::linkage::descriptor(&name, &scene));
    tools.push(super::gears::rocker::descriptor(&name, &scene));
    tools.push(super::gears::descriptor(&name, &scene));
    tools.push(super::fasteners::descriptor(&name, &scene));
    tools.push(super::thicken::descriptor(&name, &scene));
    tools
}
