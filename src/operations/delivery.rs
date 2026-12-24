//! File-free counterparts of the modelling and delivery CLI, except LOD
//! packages which explicitly name a fresh server directory.
use super::{tool, Fault, Session};
use crate::{
    animation, audit, drawing, glb,
    inspect::{
        self,
        photo::{Backend, Settings},
    },
    model::project::Projection,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::de::DeserializeOwned;
use serde_json::{json, Value};

pub(super) fn descriptors() -> Vec<Value> {
    let file = json!({"type":"string","minLength":1,"contentEncoding":"base64","contentMediaType":"model/gltf-binary"});
    let names = json!({"type":"array","items":{"type":"string"},"uniqueItems":true});
    let plan = json!({"type":"object","required":["frame","checks"],"properties":{
        "frame":{"type":"string"},"checks":{"type":"array","maxItems":128,"items":{"type":"object","required":["label","parts","metric","target","tolerance","basis"]}}
    }});
    let positive = json!({"type":"integer","minimum":1});
    let vec3 = json!({"type":"array","items":{"type":"number"},"minItems":3,"maxItems":3});
    vec![
        tool("project","Cast points onto a named part. Supply a projection frame and local 2D points in metres. Misses are null.",
            json!({"plan":{"type":"object","required":["part","right","up","points"],"properties":{
                "part":{"type":"string"},"origin":vec3,"right":vec3,"up":vec3,"offset":{"type":"number"},
                "points":{"type":"array","maxItems":32768,"items":{"type":"array","minItems":2,"maxItems":2,"items":{"type":"number"}}}
            }}}),&["plan"]),
        tool("draw","Generate a dimensioned sheet or one orthographic view. Use sectionMm with a single view for a cut.",
            json!({"format":{"type":"string","enum":["svg","pdf","dxf"],"default":"svg"},
                "view":{"type":"string","enum":["sheet","front","side","top"],"default":"sheet"},"sectionMm":{"type":"number"}}),&[]),
        tool("render","Render a studio PNG of the scene or a static GLB. Use size [3840,2160] for 4K. Camera accepts toward_camera, up, front, target and width.",
            json!({"glbBase64":file,"view":{"type":"string","enum":["iso","hero","front","side","top"]},"camera":{"type":"object"},
            "size":{"type":"array","items":{"type":"integer","minimum":1,"maximum":8192},"minItems":2,"maxItems":2,"default":[1280,720]},
            "exposure":{"type":"number","minimum":-20,"maximum":20},"rotation":{"type":"number","description":"Degrees."},
            "bounces":{"type":"integer","minimum":0,"maximum":6},"samples":{"type":"integer","minimum":1,"maximum":1024},
            "fov":{"type":"number","minimum":1,"maximum":120},"gpu":{"type":"boolean"},
            "background":{"type":"string","description":"studio, transparent or #RRGGBB"},"keepShadow":{"type":"boolean"}}),&[]),
        tool("pose","Sample an animated GLB at time in seconds and return a static GLB.",json!({"glbBase64":file,"time":{"type":"number"}}), &["glbBase64","time"]),
        tool("audit","Verify a measurement plan against decoded Packed scene geometry or a supplied GLB.",json!({"plan":plan,"glbBase64":file}),&["plan"]),
        tool("simplify","Reduce editable curve tessellation using a chord error in mm. Returns a new scene.",
            json!({"chordMm":{"type":"number","exclusiveMinimum":0},"keep":names}),&["chordMm"]),
        tool("optimize","Optimise the current scene or supplied static core GLB. Use meshopt to compress and keepPositions to protect named meshes.",
            json!({"glbBase64":file,"meshopt":{"type":"boolean"},"keepPositions":names}),&[]),
        tool("lod","Generate checked GLB levels of detail under triangle and byte budgets in a new directory.",
            json!({"dir":{"type":"string","minLength":1},"triangles":positive,"bytes":positive,"levels":{"type":"integer","minimum":1,"maximum":4},
                "bakeSize":{"type":"integer","minimum":0,"maximum":256},"audit":plan}),&["dir","triangles","bytes"]),
    ]
}

fn optional<T: DeserializeOwned>(args: &mut Value, key: &str) -> Result<Option<T>, Fault> {
    args.get_mut(key)
        .map(|v| serde_json::from_value(v.take()).map_err(|e| format!("{key}: {e}").into()))
        .transpose()
}

fn take<T: DeserializeOwned>(args: &mut Value, key: &str) -> Result<T, Fault> {
    optional(args, key)?.ok_or_else(|| format!("missing {key}").into())
}

pub(super) fn model(s: &Session, args: &Value, standard: bool) -> Result<Vec<u8>, Fault> {
    if let Some(data) = args.get("glbBase64") {
        return STANDARD
            .decode(data.as_str().ok_or("expected base64 string")?)
            .map_err(|_| "invalid glbBase64".into());
    }
    if standard {
        Ok(glb::standard(&s.meshes())?)
    } else {
        Ok(glb::packed(&s.meshes())?)
    }
}

pub(super) fn resource(filename: &str, mime: &str, bytes: &[u8]) -> Value {
    json!({"filename":filename,"mimeType":mime,"bytes":bytes.len(),"dataBase64":STANDARD.encode(bytes)})
}

fn render(s: &Session, args: &mut Value) -> Result<Value, Fault> {
    let settings = Settings {
        size: optional(args, "size")?.unwrap_or([1280, 720]),
        samples: optional(args, "samples")?.unwrap_or(4),
        bounces: optional(args, "bounces")?.unwrap_or(1),
        exposure: optional(args, "exposure")?.unwrap_or(0.),
        rotation: optional(args, "rotation")?.unwrap_or(0.),
        view: optional(args, "view")?.unwrap_or_else(|| "hero".to_owned()),
        fov: optional(args, "fov")?,
        camera: optional(args, "camera")?.unwrap_or(Value::Null),
        backend: if optional(args, "gpu")?.unwrap_or(false) {
            Backend::Gpu
        } else {
            Backend::Cpu
        },
        background: optional::<String>(args, "background")?
            .as_deref()
            .unwrap_or("studio")
            .parse()?,
        keep_shadow: optional(args, "keepShadow")?.unwrap_or(false),
        ..Default::default()
    };
    let png = settings.preview(model(s, args, false)?)?;
    Ok(json!({"pngBase64":STANDARD.encode(png),"width":settings.size[0],"height":settings.size[1]}))
}

pub(super) fn run(s: &Session, op: &str, mut args: Value) -> Result<Value, Fault> {
    match op {
        "project" => {
            let p: Projection = take(&mut args, "plan")?;
            let mesh = s
                .meshes()
                .into_iter()
                .find(|m| m.name == p.part)
                .ok_or("unknown projection part")?;
            let points = p.cast(mesh)?;
            let hits = points.iter().filter(|v| v.is_some()).count();
            Ok(json!({"hits":hits,"misses":points.len()-hits,"points":points}))
        }
        "draw" => {
            let format = args["format"].as_str().unwrap_or("svg");
            let view = args["view"].as_str().unwrap_or("sheet");
            let data = drawing::encode(&s.meshes(), format, view, args["sectionMm"].as_f64())?;
            let mime = match format {
                "pdf" => "application/pdf",
                "dxf" => "image/vnd.dxf",
                _ => "image/svg+xml",
            };
            Ok(resource(&format!("drawing.{format}"), mime, &data))
        }
        "render" => render(s, &mut args),
        "pose" => {
            let seconds = take(&mut args, "time")?;
            let posed = animation::pose(&model(s, &args, false)?, seconds)?;
            Ok(resource("pose.glb", "model/gltf-binary", &posed))
        }
        "audit" => {
            let plan = audit::Plan::parse(&args["plan"].to_string())?;
            let parts = inspect::bounds_from_bytes(model(s, &args, false)?)?;
            Ok(serde_json::to_value(plan.evaluate(&parts))?)
        }
        "simplify" => {
            let keep: Vec<String> = optional(&mut args, "keep")?.unwrap_or_default();
            crate::simplify::from_session(s, take(&mut args, "chordMm")?, &keep)
        }
        "optimize" => {
            let source = model(s, &args, true)?;
            let n = source.len();
            let keep: Vec<String> = optional(&mut args, "keepPositions")?.unwrap_or_default();
            let data = crate::optimize::from_bytes(
                source,
                optional(&mut args, "meshopt")?.unwrap_or(false),
                &keep,
            )?;
            let mut result = resource("optimized.glb", "model/gltf-binary", &data);
            result["bytes_before"] = json!(n);
            Ok(result)
        }
        "lod" => {
            let dir: String = take(&mut args, "dir")?;
            let audit = args
                .get("audit")
                .map(|v| audit::Plan::parse(&v.to_string()))
                .transpose()?;
            crate::lod::from_session(
                s,
                &dir,
                take(&mut args, "triangles")?,
                take(&mut args, "bytes")?,
                optional(&mut args, "levels")?.unwrap_or(1),
                optional(&mut args, "bakeSize")?.unwrap_or(64),
                audit,
            )
        }
        _ => Err("unknown delivery tool".into()),
    }
}
