//! FileStorage's id of a stored file. The store itself (sv.files.db, `Get`, removals) is not run:
//! docs/server/DEPLOYABLES.md § Signs.

/// `FileStorage.Type`.
#[derive(Clone, Copy)]
#[repr(u8)]
pub enum Kind {
    Png = 0,
    Jpg = 1,
    Ogg = 2,
    Sculpt = 3,
}

/// port: FileStorage.GetCRC — Ionic.Crc.CRC32 (reflected 0xEDB88320, not bit-reversed) over the
/// bytes, then the type byte; what `Store` returns.
pub fn crc(data: &[u8], kind: Kind) -> u32 {
    crc32(data.iter().chain(&[kind as u8]).copied())
}

fn crc32(bytes: impl Iterator<Item = u8>) -> u32 {
    let mut r = 0xFFFF_FFFFu32;
    for b in bytes {
        r ^= b as u32;
        for _ in 0..8 {
            r = if r & 1 != 0 { (r >> 1) ^ 0xEDB8_8320 } else { r >> 1 };
        }
    }
    !r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc32_check_value_and_type_suffix() {
        assert_eq!(crc32(b"123456789".iter().copied()), 0xCBF4_3926);
        assert_eq!(crc(b"ab", Kind::Jpg), crc32([b'a', b'b', 1].into_iter()));
    }
}
