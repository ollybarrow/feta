//! Stateless edits keep the original meshes and indices fixed during each operation.
mod appearance;
mod arguments;
mod arrays;
mod clearance;
mod distribution;
mod extension;
mod fasteners;
mod gears;
mod geometry;
mod layout;
mod linkage;
mod mesh;
mod opening;
mod parts;
mod pins;
mod projection;
pub(in crate::operations) mod recipe;
pub(in crate::operations) mod registration;
mod schema;
pub(super) mod thicken;
mod transfer;
use super::Fault;
use crate::{
    collision::bvh::Bounds,
    model::{
        math::{add, scale, sub, V},
        valid_name, Mesh, Part, Scene,
    },
    semantic::Transform,
    session::{Session, MAX_PARTS},
};
use arguments::{arg, axis, gap, index, input_scene, lengths, name, optional, positive};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{collections::HashSet, io};
pub(super) use {schema::descriptors, transfer::check_panel};

type Result<T> = std::result::Result<T, Fault>;
// Leave space in the request line to send the scene back through MCP load.
const MAX_BYTES: usize = crate::protocol::MAX_INPUT - 1024;

// Count without allocating the full serialization. A short request can ask
// for hundreds of copies of a large payload, e.g. an embedded texture.
fn encoded_size(value: &impl Serialize) -> Result<usize> {
    struct Size(usize);
    impl io::Write for Size {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0 += bytes.len();
            if self.0 > MAX_BYTES {
                return Err(io::Error::other(
                    "scene exceeds the load request byte limit",
                ));
            }
            Ok(bytes.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let mut size = Size(0);
    serde_json::to_writer(&mut size, value)?;
    Ok(size.0)
}

fn candidate(scene: Scene) -> Result<(Value, Session)> {
    encoded_size(&scene)?;
    // Exercise both the wire validators and the full mesh generator before
    // advertising this JSON as usable input to load.
    let wire = serde_json::to_value(scene)?;
    let mut checked = Session::default();
    checked.load(Scene::deserialize(&wire)?)?;
    Ok((wire, checked))
}

fn center(bounds: Bounds) -> V {
    scale(add(bounds.low, bounds.high), 0.5)
}

fn span(bounds: Bounds) -> V {
    sub(bounds.high, bounds.low)
}

fn translate(part: &mut Part, offset: V) {
    Transform {
        offset,
        pivot: [0.; 3],
        scale: 1.,
    }
    .apply(&mut part.shape);
}

struct Edit<'a> {
    scene: Scene,
    meshes: Vec<&'a Mesh>,
    bounds: Vec<Bounds>,
    selected: Vec<usize>,
    group: Bounds,
    baked: Vec<String>,
}

impl<'a> Edit<'a> {
    fn new(input: &'a Session, a: &Value) -> Result<Self> {
        let scene = input.scene();
        let meshes = input.meshes();
        let selected = if a.get("parts").is_some() {
            let names: Vec<&str> = arg(a, "parts")?;
            let mut seen = HashSet::new();
            let mut indices = Vec::new();
            for n in names {
                if !seen.insert(n) {
                    return Err(format!("repeated selection {n:?}").into());
                }
                indices.push(index(&scene, n)?);
            }
            indices
        } else {
            (0..meshes.len()).collect()
        };
        if selected.is_empty() {
            return Err("a nonempty part selection is required".into());
        }
        let bounds: Vec<Bounds> = meshes
            .iter()
            .map(|m| {
                let indices = m.indices.iter().copied();
                Bounds::of(indices.map(|i| m.positions[i as usize].map(f64::from)))
            })
            .collect();
        let selected_bounds = selected.iter().map(|&i| bounds[i]);
        let group = Bounds::of(selected_bounds.flat_map(|b| [b.low, b.high]));
        Ok(Self {
            scene,
            meshes,
            bounds,
            group,
            selected,
            baked: vec![],
        })
    }

    fn shift(&mut self, offset: V) {
        for &i in &self.selected {
            translate(&mut self.scene.parts[i], offset);
        }
    }
}

fn keep_indices(scene: &mut Scene, keep: impl Fn(usize) -> bool) {
    let mut indices = 0..;
    scene.parts.retain(|_| keep(indices.next().unwrap()));
}

pub(super) fn run(s: &Session, op: &str, mut args: Value) -> Result<Value> {
    let supplied = input_scene(&mut args)?;
    Ok(apply(supplied.as_ref().unwrap_or(s), op, &args)?.0)
}

// Keep the fully validated session so a recipe can reuse its generated meshes.
fn apply(input: &Session, op: &str, args: &Value) -> Result<(Value, Session)> {
    let mut edit = Edit::new(input, args)?;
    let mut response = json!({});
    match op {
        "scene_translate" | "scene_rotate" | "scene_scale" | "scene_mirror" | "scene_fit_box"
        | "scene_resize" => geometry::transform(&mut edit, op, args)?,
        "scene_fit_clearance" => return clearance::solve(edit, args),
        "scene_fit_cross_laps" => return opening::dados::cross::solve(edit, args),
        "scene_fit_dados" => return opening::dados::solve(edit, args),
        "scene_fit_shelf_pins" => return opening::shelf::solve(edit, args),
        "scene_fit_fasteners" => return fasteners::solve(edit, args),
        "scene_fit_linkage" => return linkage::solve(edit, args),
        "scene_fit_geared_rocker" => return gears::rocker::solve(edit, args),
        "scene_fit_gears" => return gears::solve(edit, args),
        "scene_fit_pockets" => return opening::pockets::solve(edit, args),
        "scene_fit_keyholes" => return opening::keyholes::solve(edit, args),
        "scene_fit_hatch" => return opening::hatch::solve(edit, args),
        "scene_split_panel" => return opening::split::solve(edit, args),
        "scene_fit_template" => return opening::template::solve(edit, args),
        "scene_fit_vents" => return opening::vents::solve(edit, args),
        "scene_fit_opening" => return opening::solve(edit, args),
        "scene_transfer_holes" => return transfer::solve(edit, args),
        "scene_thicken" => return thicken::solve(edit, args),
        "scene_extend" => return extension::solve(edit, args),
        "scene_distribute" if distribution::surface(args)? => {
            return distribution::solve(edit, args)
        }
        "scene_align" | "scene_place" | "scene_mate" | "scene_distribute" | "scene_stack"
        | "scene_snap" | "scene_pack" | "scene_explode" | "scene_drop" => {
            layout::arrange(&mut edit, op, args)?
        }
        "scene_clone" | "scene_linear_array" | "scene_radial_array" | "scene_grid_array"
        | "scene_path_array" => arrays::repeat(&mut edit, op, args)?,
        _ => parts::edit_parts(&mut edit, op, args, &mut response)?,
    }
    response["bakedParts"] = json!(edit.baked);
    let (wire, checked) = candidate(edit.scene)?;
    response["scene"] = wire;
    Ok((response, checked))
}
