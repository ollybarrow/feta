//! Radiance RGBE latitude-longitude maps. Decode channels without an image runtime.
use super::V;
use std::io::{BufRead, BufReader, Read};
use std::{fs::File, path::Path};

pub(in crate::inspect) struct Map {
    pub w: usize,
    pub h: usize,
    pub rgb: Vec<V>,
}

fn line(r: &mut impl BufRead) -> Result<String, String> {
    let mut s = String::new();
    let n = r.take(2049).read_line(&mut s).map_err(|e| e.to_string())?;
    if n == 0 || n > 2048 {
        return Err("bad Radiance header line".into());
    }
    Ok(s.trim().to_string())
}

fn read(r: &mut impl Read, buf: &mut [u8]) -> Result<(), String> {
    r.read_exact(buf).map_err(|_| "truncated RGBE map".into())
}

fn channel(r: &mut impl Read, mut row: &mut [u8]) -> Result<(), String> {
    while !row.is_empty() {
        let mut tag = [0];
        read(r, &mut tag)?;
        let k = tag[0] as usize;
        let n = if k > 128 { k - 128 } else { k };
        if n == 0 || n > row.len() {
            return Err("invalid RGBE run".into());
        }
        if k > 128 {
            read(r, &mut tag)?;
            row[..n].fill(tag[0]);
        } else {
            read(r, &mut row[..n])?;
        }
        row = &mut row[n..];
    }
    Ok(())
}

fn decode([r, g, b, e]: [u8; 4]) -> V {
    if e == 0 {
        return V::ZERO;
    }
    V(r as f32, g as f32, b as f32) * 2.0f32.powi(e as i32 - 136)
}

impl Map {
    pub fn open(path: &Path) -> Result<Self, String> {
        let f = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Self::parse(BufReader::new(f))
    }
    fn parse(mut r: impl BufRead) -> Result<Self, String> {
        if !matches!(line(&mut r)?.as_str(), "#?RADIANCE" | "#?RGBE") {
            return Err("expected Radiance .hdr environment".into());
        }
        let mut format = false;
        for _ in 0..128 {
            let s = line(&mut r)?;
            if s.is_empty() {
                break;
            }
            format |= s == "FORMAT=32-bit_rle_rgbe";
        }
        let size = line(&mut r)?;
        let parts: Vec<_> = size.split_whitespace().collect();
        let ["-Y", h, "+X", w] = parts[..] else {
            return Err("expected a -Y +X latitude-longitude HDR map".into());
        };
        let w = w.parse::<usize>().unwrap_or(0);
        let h = h.parse::<usize>().unwrap_or(0);
        if !format || !(1..=32767).contains(&w) || h == 0 || h > (32 << 20) / w {
            return Err("expected 32-bit_rle_rgbe up to 32 megapixels".into());
        }
        let mut rgb = Vec::new();
        let mut scan = vec![0; w * 4];
        for _ in 0..h {
            let mut tag = [0; 4];
            read(&mut r, &mut tag)?;
            if w >= 8 && tag[..2] == [2, 2] && tag[2] < 128 {
                if u16::from_be_bytes([tag[2], tag[3]]) as usize != w {
                    return Err("RGBE scanline width mismatch".into());
                }
                for ch in scan.chunks_exact_mut(w) {
                    channel(&mut r, ch)?;
                }
                rgb.extend((0..w).map(|x| decode(std::array::from_fn(|c| scan[c * w + x]))));
            } else {
                scan[..4].copy_from_slice(&tag);
                read(&mut r, &mut scan[4..])?;
                for pixel in scan.as_chunks::<4>().0 {
                    if pixel[..3] == [1, 1, 1] {
                        return Err("legacy RGBE runs are unsupported".into());
                    }
                    rgb.push(decode(*pixel));
                }
            }
        }
        Ok(Self { w, h, rgb })
    }
    pub fn sample(&self, u: f32, v: f32) -> V {
        let x = u * self.w as f32 - 0.5;
        let y = (v * self.h as f32 - 0.5).clamp(0., self.h as f32 - 1.);
        let i = (x.floor() as isize).rem_euclid(self.w as isize) as usize;
        let f = x - x.floor();
        let row = |j| {
            let j = j * self.w;
            self.rgb[j + i] * (1. - f) + self.rgb[j + (i + 1) % self.w] * f
        };
        row(y as usize) * (1. - y.fract()) + row((y as usize + 1).min(self.h - 1)) * y.fract()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn decodes_runs_and_rejects_corruption() {
        let mut bytes = b"#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n-Y 1 +X 8\n".to_vec();
        bytes.extend([2, 2, 0, 8, 136, 128, 136, 64, 136, 32, 136, 131]);
        let m = Map::parse(&bytes[..]).unwrap();
        assert_eq!(m.sample(0., 0.5).array(), [4., 2., 1.]);
        bytes.pop();
        assert!(Map::parse(&bytes[..]).is_err());
        bytes.extend([131]);
        let len = bytes.len();
        bytes[len - 2] = 137;
        assert!(Map::parse(&bytes[..]).is_err());
    }
}
