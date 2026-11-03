//! Byte-level mutations of one packet (`rsf_net::junk::mutate`): offsets below `keep` (the id
//! byte, an RPC's entity and name) are left alone unless the mutation is about them.

use crate::rng::Rng;

pub use rsf_net::junk::mutate;

/// An RPC's header: id byte, u64 entity, u32 name id.
pub const RPC_HEADER: usize = 13;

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
