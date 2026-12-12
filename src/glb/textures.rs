//! Keep the original UV grid and alpha. Only the delivery copy is repacked.
mod palette;
#[cfg(test)]
mod tests;

use crate::model::Surface;
use base64::{engine::general_purpose::STANDARD, Engine};
use png::{BitDepth, ColorType, Compression, Decoder, Encoder, FilterType, Transformations};
use std::{
    collections::{BTreeMap, HashSet},
    sync::Arc,
};

struct Image {
    width: u32,
    height: u32,
    color: ColorType,
    data: Vec<u8>,
}

impl Image {
    fn read(bytes: &[u8]) -> Result<Option<Self>, String> {
        let mut decoder = Decoder::new(bytes);
        decoder.set_transformations(Transformations::EXPAND);
        let mut reader = decoder.read_info().map_err(|e| e.to_string())?;
        let info = reader.info();
        if info.width > 2048 || info.height > 2048 || info.animation_control.is_some() {
            return Err("unsupported texture size or animation".into());
        }
        if info.bit_depth == BitDepth::Sixteen {
            return Ok(None);
        }
        let mut data = vec![0; reader.output_buffer_size()];
        let frame = reader.next_frame(&mut data).map_err(|e| e.to_string())?;
        Ok(Some(Self {
            width: frame.width,
            height: frame.height,
            color: frame.color_type,
            data,
        }))
    }

    fn lossless(&self) -> Result<Vec<u8>, String> {
        let mut out = Vec::new();
        let mut enc = Encoder::new(&mut out, self.width, self.height);
        enc.set_depth(BitDepth::Eight);
        enc.set_color(self.color);
        enc.set_compression(Compression::Best);
        enc.set_filter(FilterType::Paeth);
        let mut writer = enc.write_header().map_err(|e| e.to_string())?;
        writer
            .write_image_data(&self.data)
            .map_err(|e| e.to_string())?;
        writer.finish().map_err(|e| e.to_string())?;
        Ok(out)
    }
}

struct Asset {
    normal: bool,
    current: Vec<u8>,
    adjustable: bool,
}

impl Asset {
    fn process(&mut self, src: &str, step: u8) -> Result<(), String> {
        if step > 1 && !self.adjustable {
            return Ok(());
        }
        // Every trial reads the source to prevent cumulative color drift.
        let bytes = if step == 1 {
            crate::model::surface::decode_png(src)?
        } else {
            STANDARD.decode(src).map_err(|e| e.to_string())?
        };
        if step == 1 {
            self.current = bytes.clone();
        }
        let Some(image) = Image::read(&bytes)? else {
            return Ok(());
        };
        if step == 1 {
            self.adjustable = !self.normal && image.width * image.height > 4096;
            let exact = image.lossless()?;
            if exact.len() < self.current.len() {
                self.current = exact;
            }
        }
        if let Some(candidate) = palette::encode(&image, step)? {
            if candidate.len() < self.current.len() {
                self.current = candidate;
            }
        }
        Ok(())
    }
}

/// Return the byte sum of unique PNGs, using the same deduplication as the
/// GLB writer. A soft budget never forces a change to texture dimensions.
pub(super) fn compress(surfaces: &mut [Surface], budget: usize) -> Result<usize, String> {
    let mut assets = BTreeMap::new();
    for s in surfaces.iter() {
        for (slot, img) in s.textures().into_iter().enumerate() {
            if let Some(key) = img {
                let entry = assets.entry(key).or_insert_with(|| Asset {
                    normal: false,
                    current: Vec::new(),
                    adjustable: false,
                });
                entry.normal |= slot == 2;
            }
        }
    }
    let mut size = 0;
    for step in [1, 4, 8, 12, 16, 24] {
        for (key, asset) in &mut assets {
            asset.process(key, step)?;
        }
        let mut seen = HashSet::new();
        size = assets
            .values()
            .filter(|a| seen.insert(a.current.as_slice()))
            .map(|a| a.current.len())
            .sum();
        if size <= budget {
            break;
        }
    }
    // Keep one compressed copy of each generated map across the whole assembly.
    let encoded: BTreeMap<String, Arc<str>> = assets
        .into_iter()
        .map(|(key, asset)| (key.to_owned(), Arc::from(STANDARD.encode(asset.current))))
        .collect();
    for s in surfaces {
        for src in s.generated.iter_mut().flatten() {
            if let Some(replacement) = encoded.get(src.as_ref()) {
                *src = replacement.clone();
            }
        }
        for src in [
            &mut s.base_color_png,
            &mut s.metallic_roughness_png,
            &mut s.normal_png,
        ]
        .into_iter()
        .flatten()
        {
            *src = encoded[src].to_string();
        }
    }
    Ok(size)
}
