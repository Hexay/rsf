//! Byte-level mutations of one packet. Offsets below `keep` (the id byte, an RPC's entity and
//! name) are left alone unless the mutation is about them.

use crate::rng::{FLOATS, INTS, Rng};

/// An RPC's header: id byte, u64 entity, u32 name id.
pub const RPC_HEADER: usize = 13;

pub fn mutate(rng: &mut Rng, p: &mut Vec<u8>, keep: usize, other: Option<&[u8]>) -> &'static str {
    let keep = keep.min(p.len());
    let body = p.len() - keep;
    match rng.below(10) {
        0 => {
            for _ in 0..rng.range(1, 8) {
                if p.len() > keep {
                    let i = keep + rng.below(body);
                    p[i] ^= 1 << rng.below(8);
                }
            }
            "bitflip"
        }
        1 => {
            p.truncate(keep + rng.below(body + 1));
            "truncate"
        }
        2 => {
            let n = if rng.chance(0.1) { rng.range(4096, 300_000) } else { rng.range(1, 64) };
            p.extend(rng.bytes(n));
            "extend"
        }
        3 if body >= 4 => {
            let i = keep + rng.below(body - 3);
            let f = *rng.pick(&FLOATS).unwrap_or(&f32::NAN);
            p[i..i + 4].copy_from_slice(&f.to_le_bytes());
            "float-edge"
        }
        4 if body >= 4 => {
            let wide = body >= 8 && rng.chance(0.5);
            let v = *rng.pick(&INTS).unwrap_or(&-1);
            let i = keep + rng.below(body - if wide { 7 } else { 3 });
            if wide {
                p[i..i + 8].copy_from_slice(&v.to_le_bytes());
            } else {
                p[i..i + 4].copy_from_slice(&(v as i32).to_le_bytes());
            }
            "int-edge"
        }
        5 => {
            let i = keep + rng.below(body + 1);
            p.insert(i, rng.byte());
            "insert"
        }
        6 if body > 0 => {
            p.remove(keep + rng.below(body));
            "delete"
        }
        // A u32 that a string/bytes reader would take as a length.
        7 if body >= 4 => {
            let i = keep + rng.below(body - 3);
            let n: u32 = *rng.pick(&[0x7FFF_FFFF, 0xFFFF_FFFF, 0x1_0000, 1_000_000, 4097]).unwrap_or(&u32::MAX);
            p[i..i + 4].copy_from_slice(&n.to_le_bytes());
            "length-edge"
        }
        8 if other.is_some_and(|o| o.len() > keep) => {
            let o = other.unwrap_or_default();
            let cut = keep + rng.below(body + 1);
            let from = keep + rng.below(o.len() - keep);
            p.truncate(cut);
            p.extend_from_slice(&o[from..]);
            "splice"
        }
        _ => {
            let v = rng.byte();
            if p.len() > keep {
                let i = keep + rng.below(body);
                p[i] = v;
            }
            "byte"
        }
    }
}

/// Overwrites id-looking u64 windows (values 1025..2^32, where net ids and item uids live) with
/// `pick()`; returns how many.
pub fn swap_ids(rng: &mut Rng, p: &mut [u8], from: usize, mut pick: impl FnMut(&mut Rng) -> u64) -> usize {
    let mut n = 0;
    let mut i = from;
    while i + 8 <= p.len() {
        let mut w = [0u8; 8];
        w.copy_from_slice(&p[i..i + 8]);
        let v = u64::from_le_bytes(w);
        if (1025..1 << 32).contains(&v) && rng.chance(0.7) {
            p[i..i + 8].copy_from_slice(&pick(rng).to_le_bytes());
            n += 1;
            i += 8;
        } else {
            i += 1;
        }
    }
    n
}

pub fn set_entity(p: &mut [u8], id: u64) {
    if p.len() >= 9 {
        p[1..9].copy_from_slice(&id.to_le_bytes());
    }
}

pub fn entity_of(p: &[u8]) -> Option<u64> {
    let mut w = [0u8; 8];
    w.copy_from_slice(p.get(1..9)?);
    Some(u64::from_le_bytes(w))
}

pub fn set_name(p: &mut [u8], name: u32) {
    if p.len() >= RPC_HEADER {
        p[9..13].copy_from_slice(&name.to_le_bytes());
    }
}
