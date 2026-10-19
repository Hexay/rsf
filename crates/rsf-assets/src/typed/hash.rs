//! A stable fingerprint of a type tree: what a hand-written decoder was written against.

use crate::typetree::Node;

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

fn fnv(mut h: u64, bytes: &[u8]) -> u64 {
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(FNV_PRIME);
    }
    h
}

/// FNV-1a 64 over every node's level, type, name, byte size and meta flag, in order. Strings
/// are NUL-terminated in the stream so `("ab","c")` and `("a","bc")` differ.
pub fn tree_hash(nodes: &[Node]) -> u64 {
    nodes.iter().fold(FNV_OFFSET, |mut h, n| {
        h = fnv(h, &[n.level]);
        h = fnv(h, n.type_name.as_bytes());
        h = fnv(h, &[0]);
        h = fnv(h, n.name.as_bytes());
        h = fnv(h, &[0]);
        h = fnv(h, &n.byte_size.to_le_bytes());
        fnv(h, &n.meta_flag.to_le_bytes())
    })
}
