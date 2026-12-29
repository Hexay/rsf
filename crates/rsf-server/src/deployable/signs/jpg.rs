//! `ImageProcessing.IsValidJPG`: what an uploaded photo or poster must look like before it is stored.

/// port: ImageProcessing.IsValidJPG(byte[],int,int,bool) — a read past the end is vanilla's caught exception.
#[crate::probe::hit]
pub fn is_valid_jpg(data: &[u8], max_w: i32, max_h: i32, bypass_baseline_check: bool) -> bool {
    if data.len() < 30 || max_w < 1 || max_h < 1 || data.len() as i64 > 30 + i64::from(max_w) * i64::from(max_h) {
        return false;
    }
    let header = data[..4] == [0xFF, 0xD8, 0xFF, 0xE0]
        && data[6..11] == *b"JFIF\0"
        && data[13] == 0
        && data[14] == data[16]
        && data[15] == data[17];
    header
        && (bypass_baseline_check || is_valid_jpg_structure(data, max_w, max_h).unwrap_or(false))
        && frame_fits(data, max_w, max_h).unwrap_or(false)
}

fn be16(data: &[u8], at: usize) -> Option<usize> {
    Some(usize::from(u16::from_be_bytes([*data.get(at)?, *data.get(at + 1)?])))
}

fn within(size: usize, max: i32) -> bool {
    usize::try_from(max).is_ok_and(|max| size <= max)
}

/// `IsValidJPG`'s own walk to the first SOF0..SOF2; `None` where vanilla's indexing throws.
fn frame_fits(data: &[u8], max_w: i32, max_h: i32) -> Option<bool> {
    let mut at = 4;
    let mut len = be16(data, at)?;
    while at < data.len() {
        at += len;
        if at >= data.len() || data[at] != 0xFF {
            return Some(false);
        }
        if matches!(data.get(at + 1)?, 192..=194) {
            let (h, w) = (be16(data, at + 5)?, be16(data, at + 7)?);
            return Some(within(w, max_w) && within(h, max_h));
        }
        at += 2;
        len = be16(data, at)?;
    }
    Some(false)
}

/// port: ImageProcessing.IsValidJPGStructure — baseline only: one SOF0, then one full scan, then EOI at the very end.
#[crate::probe::hit]
fn is_valid_jpg_structure(data: &[u8], max_w: i32, max_h: i32) -> Option<bool> {
    let mut components = 0;
    let (mut scanned, mut in_scan) = (false, false);
    let mut i = 2;
    while i < data.len() {
        while in_scan && i < data.len() && data[i] != 0xFF {
            i += 1;
        }
        if i >= data.len() || data[i] != 0xFF {
            return Some(false);
        }
        i += 1;
        while i < data.len() && data[i] == 0xFF {
            i += 1;
        }
        let Some(&marker) = data.get(i) else { return Some(false) };
        i += 1;
        if in_scan && matches!(marker, 0 | 208..=215) {
            continue;
        }
        in_scan = false;
        if marker == 217 {
            return Some(scanned && i == data.len());
        }
        if data.len() - i < 2 {
            return Some(false);
        }
        let len = be16(data, i)?;
        if len < 2 || len > data.len() - i {
            return Some(false);
        }
        let end = i + len;
        match marker {
            192 => {
                if components != 0 || len < 8 {
                    return Some(false);
                }
                let (h, w) = (be16(data, i + 3)?, be16(data, i + 5)?);
                components = usize::from(data[i + 7]);
                if data[i + 2] != 8 || w < 1 || !within(w, max_w) || h < 1 || !within(h, max_h) {
                    return Some(false);
                }
                if !(1..=4).contains(&components) || len != 8 + components * 3 {
                    return Some(false);
                }
            }
            218 => {
                if components == 0 || scanned || len != 6 + components * 2 {
                    return Some(false);
                }
                if usize::from(data[i + 2]) != components || data[end - 3..end] != [0, 63, 0] {
                    return Some(false);
                }
                (scanned, in_scan) = (true, true);
            }
            196 | 219 | 221 | 224..=239 | 254 => {}
            _ => return Some(false),
        }
        if marker == 221 && len != 4 {
            return Some(false);
        }
        i = end;
    }
    Some(false)
}
