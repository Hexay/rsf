//! `colliders.bin`'s trailing sections after the stages: `IGNR` (terrain-ignore volumes), then
//! `PRVB` (Prevent_Building colliders and their monument names). Pre-volume readers stop before
//! `IGNR`, pre-PRVB readers right after it.

use std::collections::HashMap;
use std::io;

use super::codec::{Reader, bad, put_parts, put_str, put_u32, read_parts};
use super::{ColliderLibrary, Part};

const IGNORES: &[u8; 4] = b"IGNR";
const PREVENT: &[u8; 4] = b"PRVB";

pub(super) type Sections = (HashMap<u32, Vec<Part>>, HashMap<u32, Vec<(Part, String)>>);

pub(super) fn encode(w: &mut Vec<u8>, lib: &ColliderLibrary) {
    // IGNR stays first (even empty) so that pre-PRVB readers, which stop after it, still load.
    if !lib.ignores.is_empty() || !lib.prevent.is_empty() {
        w.extend_from_slice(IGNORES);
        let mut ids: Vec<&u32> = lib.ignores.keys().collect();
        ids.sort_unstable();
        put_u32(w, ids.len() as u32);
        for id in ids {
            put_u32(w, *id);
            put_parts(w, &lib.ignores[id]);
        }
    }
    if !lib.prevent.is_empty() {
        w.extend_from_slice(PREVENT);
        let mut ids: Vec<&u32> = lib.prevent.keys().collect();
        ids.sort_unstable();
        put_u32(w, ids.len() as u32);
        for id in ids {
            let (parts, names): (Vec<Part>, Vec<&String>) =
                lib.prevent[id].iter().map(|(p, n)| (p.clone(), n)).unzip();
            put_u32(w, *id);
            put_parts(w, &parts);
            names.into_iter().for_each(|n| put_str(w, n));
        }
    }
}

pub(super) fn decode(r: &mut Reader, meshes: usize) -> io::Result<Sections> {
    let mut ignores = HashMap::new();
    let mut prevent = HashMap::new();
    while r.at < r.bytes.len() {
        match r.take(4)? {
            t if t == IGNORES => {
                for _ in 0..r.u32()? {
                    let id = r.u32()?;
                    ignores.insert(id, read_parts(r, true, meshes)?);
                }
            }
            t if t == PREVENT => {
                for _ in 0..r.u32()? {
                    let id = r.u32()?;
                    let parts = read_parts(r, true, meshes)?;
                    let named = parts
                        .into_iter()
                        .map(|p| Ok((p, r.string()?)))
                        .collect::<io::Result<Vec<_>>>()?;
                    prevent.insert(id, named);
                }
            }
            _ => return Err(bad("unknown trailing section")),
        }
    }
    Ok((ignores, prevent))
}
