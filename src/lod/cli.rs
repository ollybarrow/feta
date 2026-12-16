use super::{count, features, search::Source};
use crate::{
    audit::Plan,
    operations::{self, Fault},
};
use serde_json::{json, Value};
use std::{fs, io::Read, path::Path};

#[derive(Default)]
struct Options<'a> {
    input: &'a str,
    output: &'a str,
    triangles: usize,
    bytes: usize,
    levels: usize,
    bake_size: usize,
    audit: Option<Plan>,
}

fn number(s: &str) -> Result<usize, Fault> {
    s.parse()
        .map_err(|_| format!("expected an unsigned integer, got {s:?}").into())
}

fn parse(args: &[String]) -> Result<Options<'_>, Fault> {
    let Some((input, flags)) = args.split_first() else {
        return Err("lod requires a scene".into());
    };
    let mut o = Options {
        input,
        levels: 1,
        bake_size: 64,
        ..Options::default()
    };
    let mut seen = std::collections::HashSet::new();
    for pair in flags.chunks(2) {
        let [flag, value] = pair else {
            return Err("missing lod option value".into());
        };
        if !seen.insert(flag) {
            return Err(format!("repeated option {flag}").into());
        }
        match flag.as_str() {
            "--triangles" => o.triangles = number(value)?,
            "--bytes" => o.bytes = number(value)?,
            "--levels" => o.levels = number(value)?,
            "--bake-size" => o.bake_size = number(value)?,
            "--audit" => {
                let mut text = String::new();
                fs::File::open(value)?
                    .take(65537)
                    .read_to_string(&mut text)?;
                o.audit = Some(Plan::parse(&text)?);
            }
            "-o" => o.output = value,
            _ => return Err(format!("unknown lod option {flag}").into()),
        }
    }
    check(o)
}

fn check(o: Options<'_>) -> Result<Options<'_>, Fault> {
    if o.triangles == 0 || o.bytes == 0 || o.output.is_empty() {
        return Err("lod requires positive --triangles and --bytes and -o NEW_DIR".into());
    }
    if !(1..=4).contains(&o.levels) || !(o.bake_size == 0 || (16..=256).contains(&o.bake_size)) {
        return Err("expected --levels 1..4 and --bake-size 0 or 16..256".into());
    }
    if Path::new(o.output).try_exists()? {
        return Err("lod output already exists".into());
    }
    Ok(o)
}

pub fn run(args: &[String]) -> Result<Value, Fault> {
    let o = parse(args)?;
    let session = operations::read_scene(Path::new(o.input))?;
    build(&session, o)
}

pub(crate) fn from_session(
    session: &crate::session::Session,
    dir: &str,
    triangles: usize,
    bytes: usize,
    levels: usize,
    bake: usize,
    audit: Option<Plan>,
) -> Result<Value, Fault> {
    operations::output_directory(Path::new(dir))?;
    let opts = check(Options {
        output: dir,
        triangles,
        bytes,
        levels,
        bake_size: bake,
        audit,
        ..Default::default()
    })?;
    build(session, opts)
}

fn build(session: &crate::session::Session, o: Options<'_>) -> Result<Value, Fault> {
    let scene = session.scene();
    let high = session.meshes();
    let total: usize = high.iter().map(|m| count(m)).sum();
    if total == 0 {
        return Err("empty scene".into());
    }
    let source = Source {
        scene: &scene,
        high: &high,
        total,
        span: features::size(&high),
        bytes: o.bytes,
        plan: o.audit.as_ref(),
        bake_size: o.bake_size,
    };
    let out = Path::new(o.output);
    let parent = out
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let staging = tempfile::tempdir_in(parent)?;
    let mut levels = vec![];
    let mut target = o.triangles;
    for i in 0..o.levels {
        let c = source.fit(staging.path(), target, i)?;
        let name = format!("lod{i}.glb");
        fs::write(staging.path().join(&name), &c.file)?;
        let audit = if let Some(report) = c.audit {
            let filename = format!("lod{i}-audit.json");
            fs::write(
                staging.path().join(&filename),
                serde_json::to_vec_pretty(&report)?,
            )?;
            Some(filename)
        } else {
            None
        };
        levels.push(
            json!({"path":name,"triangles":c.triangles,"vertices":c.vertices,
            "bytes":c.file.len(),"target_triangles":target,"attempts":c.attempts,
            "texture_bytes":c.textures,"reduced_palette":c.palette,"baked":c.baked,"audit":audit,"chord_mm":c.tol*1000.}),
        );
        target = c.triangles * 17 / 20;
    }
    let manifest = json!({"source_triangles":total,"source_parts":high.len(),
        "max_bytes":o.bytes,"bake_size":o.bake_size,"levels":levels});
    fs::write(
        staging.path().join("manifest.json"),
        serde_json::to_vec_pretty(&manifest)?,
    )?;
    // Reserve exclusively only after every decoded level has passed.
    fs::create_dir(out)?;

    for entry in fs::read_dir(staging.path())? {
        let entry = entry?;
        if entry.file_name() != "candidate.glb" && entry.file_name() != "manifest.json" {
            fs::rename(entry.path(), out.join(entry.file_name()))?;
        }
    }
    fs::rename(
        staging.path().join("manifest.json"),
        out.join("manifest.json"),
    )?;
    Ok(manifest)
}
