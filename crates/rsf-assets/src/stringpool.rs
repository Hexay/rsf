//! Heuristic StringPool id -> prefab path scan over raw bytes: a Unity string ending in
//! `.prefab` immediately followed by a non-zero u32. Prefer `manifest::Manifest`, which reads
//! the exact table; this is the fallback for a file without type trees.

use std::collections::BTreeMap;

const MAX_PATH: usize = 300;
const MIN_PATH: usize = 12;

/// Bytes to carry between buffers so an entry split across a boundary is still seen.
pub const OVERLAP: usize = MAX_PATH + 16;

pub type Pool = BTreeMap<u32, String>;

fn plausible_path(b: &[u8]) -> bool {
    b.ends_with(b".prefab") && b.iter().all(|c| c.is_ascii_graphic() || *c == b' ')
}

pub fn scan(data: &[u8], out: &mut Pool) {
    if data.len() < 8 {
        return;
    }
    for i in 0..data.len() - 8 {
        let len = u32::from_le_bytes([data[i], data[i + 1], data[i + 2], data[i + 3]]) as usize;
        if !(MIN_PATH..=MAX_PATH).contains(&len) {
            continue;
        }
        let start = i + 4;
        let aligned = (len + 3) & !3;
        let Some(text) = data.get(start..start + len) else {
            continue;
        };
        if !plausible_path(text) {
            continue;
        }
        let Some(h) = data.get(start + aligned..start + aligned + 4) else {
            continue;
        };
        let hash = u32::from_le_bytes([h[0], h[1], h[2], h[3]]);
        if hash != 0 {
            out.insert(hash, String::from_utf8_lossy(text).into_owned());
        }
    }
}

/// `.../monument/large/launch_site_1.prefab` -> "Launch Site 1". Drops a leading `ue_` folder
/// marker and a trailing single-letter variant suffix.
pub fn friendly_name(path: &str) -> String {
    let stem = path
        .rsplit('/')
        .next()
        .unwrap_or(path)
        .trim_end_matches(".prefab");
    let mut words: Vec<&str> = stem.split('_').filter(|w| !w.is_empty()).collect();
    if words.first() == Some(&"ue") {
        words.remove(0);
    }
    if words.len() > 1
        && words
            .last()
            .is_some_and(|w| w.len() == 1 && w.chars().all(|c| c.is_ascii_alphabetic()))
    {
        words.pop();
    }
    words
        .iter()
        .map(|w| {
            let mut c = w.chars();
            match c.next() {
                Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}
