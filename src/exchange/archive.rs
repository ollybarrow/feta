//! Deterministic, stored ZIP32 for the in-memory 3MF and USDZ packages.
use flate2::Crc;
use std::collections::HashSet;

pub(super) fn store(entries: &[(&str, &[u8])], align64: bool) -> Result<Vec<u8>, String> {
    if entries.is_empty() || entries.len() >= u16::MAX as usize {
        return Err("invalid ZIP32 file count".into());
    }
    let mut names = HashSet::new();
    let mut out = Vec::new();
    let mut directory = Vec::new();
    for &(name, data) in entries {
        if name.len() > u16::MAX as usize
            || !name.is_ascii()
            || name.contains(['\\', ':'])
            || name.bytes().any(|b| b.is_ascii_control())
            || name.split('/').any(|s| matches!(s, "" | "." | ".."))
            || !names.insert(name)
        {
            return Err("invalid or duplicate ZIP entry name".into());
        }
        let offset = out.len() as u64;
        let start = offset + 30 + name.len() as u64;
        // USDZ aligns file data, not headers. Reserve the four bytes of the
        // local extra field itself even when just one padding byte is needed.
        let extra = if align64 && !start.is_multiple_of(64) {
            (start + 4).next_multiple_of(64) - start
        } else {
            0
        };
        let total = start
            + extra
            + data.len() as u64
            + directory.len() as u64
            + 46
            + name.len() as u64
            + 22;
        if total >= u32::MAX as u64 || total > isize::MAX as u64 {
            return Err("package exceeds ZIP32 size limit".into());
        }
        let mut crc = Crc::new();
        crc.update(data);
        out.extend(b"PK\x03\x04");
        directory.extend(b"PK\x01\x02");
        directory.extend(20u16.to_le_bytes()); // Made by ZIP 2.0.
        for (buf, padding) in [(&mut out, extra as u16), (&mut directory, 0)] {
            // Version, flags, storage method, midnight, 1980-01-01.
            buf.extend([20, 0, 0, 0, 0, 0, 0, 0, 33, 0]);
            buf.extend(crc.sum().to_le_bytes());
            buf.extend((data.len() as u32).to_le_bytes());
            buf.extend((data.len() as u32).to_le_bytes());
            buf.extend((name.len() as u16).to_le_bytes());
            buf.extend(padding.to_le_bytes());
        }
        directory.extend([0; 10]); // No comment, disk number or attributes.
        directory.extend((offset as u32).to_le_bytes());
        directory.extend(name.as_bytes());
        out.extend(name.as_bytes());
        if extra != 0 {
            out.extend(0x1986u16.to_le_bytes());
            out.extend((extra as u16 - 4).to_le_bytes());
            out.resize((start + extra) as usize, 0);
        }
        out.extend_from_slice(data);
    }

    let offset = out.len() as u32;
    out.extend_from_slice(&directory);
    out.extend(b"PK\x05\x06");
    out.extend([0; 4]);
    out.extend((entries.len() as u16).to_le_bytes());
    out.extend((entries.len() as u16).to_le_bytes());
    out.extend((directory.len() as u32).to_le_bytes());
    out.extend(offset.to_le_bytes());
    out.extend([0; 2]);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc_directory_and_alignment_for_every_header_remainder() {
        for n in 1..=64 {
            let name = "x".repeat(n);
            let zip = store(&[(&name, b"123456789"), ("tex/a.png", b"abc")], true).unwrap();
            let short = |i: usize| u16::from_le_bytes(zip[i..i + 2].try_into().unwrap()) as usize;
            let word = |i: usize| u32::from_le_bytes(zip[i..i + 4].try_into().unwrap()) as usize;
            let end = zip.len() - 22;
            assert_eq!(short(end + 10), 2);
            let mut central = word(end + 16);
            assert_eq!(central + word(end + 12), end);
            let mut local = 0;
            for (len, crc) in [(9, 0xcbf43926), (3, 0x352441c2)] {
                assert_eq!(word(central + 42), local);
                assert_eq!(word(central + 16), crc);
                assert_eq!(word(local + 14), crc);
                assert_eq!(word(local + 18), len);
                let extra = short(local + 28);
                let start = local + 30 + short(local + 26);
                if extra != 0 {
                    assert_eq!(short(start + 2) + 4, extra);
                }
                assert_eq!((start + extra) % 64, 0);
                local = start + extra + len;
                central += 46 + short(central + 28);
            }
            assert_eq!(central, end);
            assert_eq!(local, word(end + 16));
        }
    }

    #[test]
    fn rejects_unsafe_and_duplicate_paths() {
        for name in ["", "/file", "a/../file", "a\\file", "a\0file", "c:file"] {
            assert!(store(&[(name, &[])], false).is_err());
        }
        assert!(store(&[("a", &[]), ("a", &[])], false).is_err());
    }
}
