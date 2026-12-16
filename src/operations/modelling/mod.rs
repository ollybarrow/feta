//! Stateless scene edits. The source meshes and indices remain fixed throughout
//! each operation, including when a copy is made from an earlier part.
mod arrays;
mod geometry;
mod layout;
mod parts;
mod schema;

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
pub(super) use schema::descriptors;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{collections::HashSet, io};

type Result<T> = std::result::Result<T, Fault>;
// Leave space in the request line to send the scene back through MCP load.
const MAX_BYTES: usize = crate::protocol::MAX_INPUT - 1024;

fn arg<'a, T: Deserialize<'a>>(a: &'a Value, key: &str) -> Result<T> {
    let value = a.get(key).ok_or_else(|| format!("missing {key}"))?;
    T::deserialize(value).map_err(|e| format!("invalid {key}: {e}").into())
}

fn optional<'a, T: Deserialize<'a>>(a: &'a Value, key: &str, default: T) -> Result<T> {
    if a.get(key).is_some() {
        arg(a, key)
    } else {
        Ok(default)
    }
}

fn name<'a>(a: &'a Value, key: &str) -> Result<&'a str> {
    let text: &str = arg(a, key)?;
    if !valid_name(text) {
        return Err(format!("invalid {key}").into());
    }
    Ok(text)
}

fn axis(a: &Value) -> Result<usize> {
    match arg(a, "axis")? {
        "x" => Ok(0),
        "y" => Ok(1),
        "z" => Ok(2),
        _ => Err("axis must be x, y or z".into()),
    }
}

fn positive(x: f64) -> Result<f64> {
    if x > 0. {
        Ok(x)
    } else {
        Err("expected a positive length or factor".into())
    }
}

fn lengths<const N: usize>(values: [f64; N]) -> Result<[f64; N]> {
    for v in values {
        positive(v)?;
    }
    Ok(values)
}

fn gap(a: &Value, key: &str) -> Result<f64> {
    let v = optional(a, key, 0.)?;
    if v < 0. {
        return Err(format!("{key} cannot be negative").into());
    }
    Ok(v)
}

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

fn validated(scene: Scene) -> Result<Value> {
    encoded_size(&scene)?;
    // Exercise both the wire validators and the full mesh generator before
    // advertising this JSON as usable input to load.
    let wire = serde_json::to_value(scene)?;
    Session::default().load(Scene::deserialize(&wire)?)?;
    Ok(wire)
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
                Bounds::of(
                    m.indices
                        .iter()
                        .map(|&i| m.positions[i as usize].map(f64::from)),
                )
            })
            .collect();
        let group = Bounds::of(
            selected
                .iter()
                .flat_map(|&i| [bounds[i].low, bounds[i].high]),
        );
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

fn index(scene: &Scene, n: &str) -> Result<usize> {
    scene
        .parts
        .iter()
        .position(|p| p.name == n)
        .ok_or_else(|| format!("unknown part {n:?}").into())
}

pub(super) fn run(s: &Session, op: &str, mut args: Value) -> Result<Value> {
    let mut supplied = Session::default();
    let input = if let Some(scene) = args.get_mut("scene") {
        supplied.load(serde_json::from_value(scene.take())?)?;
        &supplied
    } else {
        s
    };
    let mut edit = Edit::new(input, &args)?;
    let mut response = json!({});
    match op {
        "scene_translate" | "scene_rotate" | "scene_scale" | "scene_mirror" | "scene_fit_box"
        | "scene_resize" => geometry::transform(&mut edit, op, &args)?,
        "scene_align" | "scene_place" | "scene_mate" | "scene_distribute" | "scene_stack"
        | "scene_snap" | "scene_pack" | "scene_explode" | "scene_drop" => {
            layout::arrange(&mut edit, op, &args)?
        }
        "scene_clone" | "scene_linear_array" | "scene_radial_array" | "scene_grid_array"
        | "scene_path_array" => arrays::repeat(&mut edit, op, &args)?,
        _ => parts::edit_parts(&mut edit, op, &args, &mut response)?,
    }
    response["bakedParts"] = json!(edit.baked);
    response["scene"] = validated(edit.scene)?;
    Ok(response)
}
