//! The `.trig` sidecar (`triggers`): magic, the build, the trigger meshes, then per prefab its
//! trigger parts and the destroying components over them. Little-endian like `colliders.bin`.

use std::io;

use super::codec::{Reader, bad, put_meshes, put_parts, put_str, put_u32, read_meshes, read_parts};
use super::codec_sections::{put_destroy_kind, put_list, read_destroy_kind, read_list};
use super::triggers::{TriggerDestroyer, Triggers};

const MAGIC: &[u8; 8] = b"RSFTRG01";

pub(super) fn encode(build: &str, t: &Triggers) -> Vec<u8> {
    let mut w = Vec::new();
    w.extend_from_slice(MAGIC);
    put_str(&mut w, build);
    put_meshes(&mut w, &t.meshes);
    let mut ids: Vec<u32> = t.parts.keys().copied().collect();
    ids.sort_unstable();
    put_u32(&mut w, ids.len() as u32);
    for id in ids {
        put_u32(&mut w, id);
        put_parts(&mut w, &t.parts[&id]);
        let destroyers = t.destroyers.get(&id).map_or(&[][..], Vec::as_slice);
        put_u32(&mut w, destroyers.len() as u32);
        for d in destroyers {
            put_destroy_kind(&mut w, d.kind, &d.chain);
            put_list(&mut w, &d.triggers);
        }
    }
    w
}

/// The sidecar's build and triggers.
pub(super) fn decode(bytes: &[u8]) -> io::Result<(String, Triggers)> {
    let mut r = Reader { bytes, at: 0 };
    if r.take(8)? != MAGIC {
        return Err(bad("not a triggers sidecar (bad magic)"));
    }
    let build = r.string()?;
    let mut t = Triggers { meshes: read_meshes(&mut r)?, ..Triggers::default() };
    for _ in 0..r.u32()? {
        let id = r.u32()?;
        let parts = read_parts(&mut r, true, t.meshes.len())?;
        let destroyers = (0..r.u32()?)
            .map(|_| {
                let (kind, chain) = read_destroy_kind(&mut r)?;
                let triggers = read_list(&mut r)?;
                if triggers.iter().any(|&k| k as usize >= parts.len()) {
                    return Err(bad("trigger destroyer index out of range"));
                }
                Ok(TriggerDestroyer { kind, chain, triggers })
            })
            .collect::<io::Result<Vec<_>>>()?;
        if !destroyers.is_empty() {
            t.destroyers.insert(id, destroyers);
        }
        t.parts.insert(id, parts);
    }
    if r.at != r.bytes.len() {
        return Err(bad("trailing bytes after the triggers"));
    }
    Ok((build, t))
}
