//! Read the two referenced package parts in memory. No extraction, URL resolution,
//! DTDs or external 3MF Production parts.
use quick_xml::{events::Event, name::ResolveResult, NsReader, XmlVersion};
use std::{
    borrow::Cow,
    io::{Cursor, Read},
};
use zip::{unstable::read::ZipIterable, ZipArchive};

const LIMIT: u64 = 256 * 1024 * 1024;
const RELS: &[u8] = b"http://schemas.openxmlformats.org/package/2006/relationships";
const MODEL: &str = "http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel";
pub(super) const CORE: &[u8] = b"http://schemas.microsoft.com/3dmanufacturing/core/2015/02";
pub(super) const MATERIAL: &str = "http://schemas.microsoft.com/3dmanufacturing/material/2015/02";

fn entry(archive: &mut ZipArchive<Cursor<&[u8]>>, name: &str, max: u64) -> Result<Vec<u8>, String> {
    let file = archive.by_name(name).map_err(|e| format!("{name}: {e}"))?;
    let size = file.size();
    if size > max {
        return Err(format!("{name} exceeds {max} bytes"));
    }
    // Never trust declared sizes. Read through EOF to verify the ZIP checksum.
    let mut data = Vec::new();
    file.take(size + 1)
        .read_to_end(&mut data)
        .map_err(|e| format!("{name}: {e}"))?;
    if data.len() as u64 != size {
        return Err("incorrect ZIP entry size".into());
    }
    Ok(data)
}

pub(super) fn model(data: &[u8]) -> Result<Vec<u8>, String> {
    if data.len() as u64 > LIMIT {
        return Err("package exceeds 256 MiB".into());
    }
    let cursor = Cursor::new(data);
    let bad_zip = |e| format!("invalid ZIP: {e}");
    // Bound central-directory metadata before constructing the index.
    let count = ZipIterable::try_new(cursor.clone(), Default::default())
        .map_err(bad_zip)?
        .len();
    if count > 4096 {
        return Err("package exceeds 4096 ZIP entries".into());
    }
    let mut archive = ZipArchive::new(cursor).map_err(bad_zip)?;
    archive.validate_header_consistency().map_err(bad_zip)?;
    let mut target = None;
    let rels = entry(&mut archive, "_rels/.rels", 1024 * 1024)?;
    walk(&rels, RELS, |path, a| {
        match path {
            "/Relationships" => {}
            "/Relationships/Relationship" => {
                if a.get("Type") == Some(MODEL) {
                    let name = a.need("Target")?;
                    let name = name.strip_prefix('/').unwrap_or(name);
                    if a.get("TargetMode").unwrap_or("Internal") != "Internal"
                        || name.contains(['\\', ':', '?', '#', '%'])
                        || name.split('/').any(|part| matches!(part, "" | "." | ".."))
                    {
                        return Err("external or unsafe model target".into());
                    }
                    if target.replace(name.to_owned()).is_some() {
                        return Err("multiple start models".into());
                    }
                }
            }
            _ => return Err("invalid package relationships".into()),
        }
        Ok(())
    })?;
    let name = target.ok_or("missing start model relationship")?;
    entry(&mut archive, &name, LIMIT)
}

#[derive(Default)]
pub(super) struct Attributes<'a>(Vec<(&'a str, Cow<'a, str>)>);

impl Attributes<'_> {
    pub(super) fn get(&self, key: &str) -> Option<&str> {
        self.0
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, v)| v.as_ref())
    }

    pub(super) fn need(&self, key: &str) -> Result<&str, String> {
        self.get(key)
            .ok_or_else(|| format!("missing {key} attribute"))
    }

    pub(super) fn number<T: std::str::FromStr>(&self, key: &str) -> Result<T, String> {
        self.need(key)?
            .parse()
            .map_err(|_| format!("invalid {key}"))
    }
}

/// Normalize namespaces and stream start tags with a bounded path. The path
/// makes misplaced geometry an error instead of accidentally attaching it to
/// the most recently parsed object.
pub(super) fn walk(
    xml: &[u8],
    namespace: &[u8],
    mut visit: impl FnMut(&str, &Attributes) -> Result<(), String>,
) -> Result<(), String> {
    let xml = std::str::from_utf8(xml).map_err(|_| "expected UTF-8 XML")?;
    let mut reader = NsReader::from_str(xml);
    reader.config_mut().expand_empty_elements = true;
    let decoder = reader.decoder();
    let mut path = String::new();
    let mut seen_root = false;
    loop {
        let (ns, event) = reader.read_resolved_event().map_err(|e| e.to_string())?;
        match event {
            Event::Start(tag) => {
                if path.is_empty() && std::mem::replace(&mut seen_root, true) {
                    return Err("multiple XML roots".into());
                }
                if tag.len() > 65536 || tag.name().0.len() > 128 || path.len() > 512 {
                    return Err("XML tag or path too long".into());
                }
                path.push('/');
                match ns {
                    ResolveResult::Bound(ns) if ns.0 == namespace => {}
                    ResolveResult::Bound(ns)
                        if namespace == CORE && ns.0 == MATERIAL.as_bytes() =>
                    {
                        path.push_str("m:");
                    }
                    _ => return Err(format!("unsupported XML namespace on {:?}", tag.name())),
                }
                path.push_str(
                    std::str::from_utf8(tag.local_name().as_ref())
                        .map_err(|_| "invalid element")?,
                );
                let mut attrs = Attributes::default();
                for attribute in tag.attributes() {
                    if attrs.0.len() >= 64 {
                        return Err("too many XML attributes".into());
                    }
                    let a = attribute.map_err(|e| e.to_string())?;
                    let key = std::str::from_utf8(a.key.0).map_err(|_| "invalid attribute")?;
                    if key.ends_with(":path") || key.ends_with(":slicestackid") {
                        return Err("external components and slice stacks are unsupported".into());
                    }
                    let value = a
                        .decoded_and_normalized_value(XmlVersion::Implicit1_0, decoder)
                        .map_err(|e| e.to_string())?;
                    attrs.0.push((key, value));
                }
                visit(&path, &attrs)?;
            }
            Event::End(_) => path.truncate(path.rfind('/').ok_or("unexpected closing tag")?),
            Event::DocType(_) => return Err("XML document types are forbidden".into()),
            Event::Eof if seen_root && path.is_empty() => return Ok(()),
            Event::Eof => return Err("missing or incomplete XML root".into()),
            Event::Text(t) if t.iter().all(u8::is_ascii_whitespace) => {}
            Event::Text(_) | Event::GeneralRef(_) | Event::CData(_)
                if !path.ends_with("/metadata") =>
            {
                return Err("unexpected text in XML".into());
            }
            _ => {}
        }
    }
}
