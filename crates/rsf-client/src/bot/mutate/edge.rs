//! Edge values for one argument by its surface read type (`msg.read.*`), and wrong ids: zero,
//! max, never allocated, vanished, or an id of another kind (an item uid where a net id goes).

use rsf_net::junk::{JunkRng, proto_fields};
use serde_json::json;

use super::super::args::Encoded;
use super::super::rng::Rng;
use super::super::view::View;

/// Ids the bot knows, by kind.
pub struct Pools {
    pub own: u64,
    pub items: Vec<u64>,
    pub containers: Vec<u64>,
    pub entities: Vec<u64>,
    pub gone: Vec<u64>,
    /// Past every net id in view: not allocated yet.
    pub unknown: u64,
}

impl Pools {
    pub fn of(v: &View, gone: &[u64]) -> Self {
        let mut containers = vec![v.main_uid, v.belt_uid];
        containers.extend(&v.loot_containers);
        containers.retain(|c| *c != 0);
        let newest = v.near.iter().map(|n| n.id).chain([v.own_id]).max().unwrap_or(0);
        Self {
            own: v.own_id,
            items: v.items.iter().map(|i| i.uid).collect(),
            containers,
            entities: v.near.iter().take(16).map(|n| n.id).collect(),
            gone: gone.to_vec(),
            unknown: newest + 100_000,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdKind {
    Entity,
    Item,
    Container,
}

/// A wrong id for a slot that wants `want`, with its label.
pub fn wrong_id(r: &mut Rng, p: &Pools, want: IdKind) -> (u64, &'static str) {
    let pick = |r: &mut Rng, v: &[u64]| r.pick(v).copied();
    let other = match want {
        IdKind::Entity => pick(r, &p.items).map(|i| (i, "item-uid")),
        IdKind::Item => pick(r, &p.entities).map(|i| (i, "net-id")),
        IdKind::Container => pick(r, &p.items).map(|i| (i, "item-uid")),
    };
    match r.below(7) {
        0 => (0, "zero"),
        1 => (u64::MAX, "max"),
        2 => (p.unknown + r.below(1000) as u64, "unknown"),
        3 => pick(r, &p.gone).map_or((p.unknown, "unknown"), |g| (g, "gone")),
        4 if want != IdKind::Entity => (p.own, "own-player"),
        5 => (u64::from(u32::MAX) + 1, "u32-overflow"),
        _ => other.unwrap_or((1, "low")),
    }
}

fn floats(e: &mut Encoded, r: &mut Rng, n: usize) {
    let (mut b, mut note) = (Vec::new(), Vec::new());
    for _ in 0..n {
        let f = if r.chance(0.5) { r.edge_f32() } else { r.range_f32(-2.0, 2.0) };
        b.extend(f.to_le_bytes());
        note.push(format!("{f:?}"));
    }
    e.raw(&b, json!(note));
}

/// A string reader's edge: empty, long, invalid UTF-8, control characters, a length that lies.
fn string(e: &mut Encoded, r: &mut Rng) {
    let (b, note): (Vec<u8>, String) = match r.below(7) {
        0 => (Vec::new(), "empty".into()),
        1 => (vec![b'A'; 4096], "4096 A".into()),
        2 if r.chance(0.1) => (vec![b'A'; 70_000], "70000 A".into()),
        3 => (vec![0xFF, 0xFE, 0xC0, 0x80, 0xED, 0xA0, 0x80], "invalid utf-8".into()),
        4 => ("\0\r\n\t\u{202e}🦀%s%n\"".as_bytes().to_vec(), "control/unicode".into()),
        5 => {
            let mut out = 0x7FFF_FFFFu32.to_le_bytes().to_vec();
            out.extend(b"junk");
            e.raw(&out, json!("length 2^31-1, 4 bytes"));
            return;
        }
        _ => {
            let w = *r.pick(rsf_net::junk::WORDS).unwrap_or(&"");
            (w.as_bytes().to_vec(), format!("{w:?}"))
        }
    };
    let mut out = (b.len() as u32).to_le_bytes().to_vec();
    out.extend(&b);
    e.raw(&out, json!(note));
}

fn bytes_with_size(e: &mut Encoded, r: &mut Rng) {
    let (len, body, note) = match r.below(4) {
        0 => (0u32, Vec::new(), "size 0"),
        1 => (u32::MAX, Vec::new(), "size u32::MAX, no data"),
        2 => (1000, r.bytes(3), "size 1000, 3 bytes"),
        _ => (65_536, r.bytes(65_536), "64 KiB junk"),
    };
    let mut out = len.to_le_bytes().to_vec();
    out.extend(body);
    e.raw(&out, json!(note));
}

/// Writes an edge value for one `read`; false when the read has none (the valid one goes out).
pub fn arg(e: &mut Encoded, read: &str, r: &mut Rng, p: &Pools) -> bool {
    let read = read.to_ascii_lowercase();
    let int = |r: &mut Rng| r.edge_int();
    match read.as_str() {
        "bool" | "bit" => {
            let b = *r.pick(&[2u8, 255]).unwrap_or(&2);
            e.raw(&[b], json!(b));
        }
        "int8" | "uint8" | "byte" | "sbyte" => {
            let b = *r.pick(&[0u8, 127, 128, 255]).unwrap_or(&255);
            e.raw(&[b], json!(b));
        }
        "int16" | "uint16" => {
            let v = *r.pick(&[0u16, 0x7FFF, 0x8000, 0xFFFF]).unwrap_or(&0xFFFF);
            e.raw(&v.to_le_bytes(), json!(v));
        }
        "int32" | "uint32" | "int" | "uint" => {
            let v = int(r) as i32;
            e.raw(&v.to_le_bytes(), json!(v));
        }
        "int64" | "uint64" | "long" | "ulong" => {
            let (v, note) = if r.chance(0.5) { wrong_id(r, p, IdKind::Entity) } else { (int(r) as u64, "int-edge") };
            e.raw(&v.to_le_bytes(), json!([v, note]));
        }
        "entityid" | "networkableid" => id(e, r, p, IdKind::Entity),
        "itemid" => id(e, r, p, IdKind::Item),
        "itemcontainerid" => id(e, r, p, IdKind::Container),
        "float" | "single" => floats(e, r, 1),
        "double" => {
            let v = *r.pick(&[f64::NAN, f64::INFINITY, f64::NEG_INFINITY, f64::MAX, 5e-324, -0.0]).unwrap_or(&f64::NAN);
            e.raw(&v.to_le_bytes(), json!(format!("{v:?}")));
        }
        "vector3" => floats(e, r, 3),
        "ray" => floats(e, r, 6),
        "color" | "quaternion" => floats(e, r, 4),
        "string" | "stringraw" | "stringmultiline" => string(e, r),
        s if s.contains("byteswithsize") => bytes_with_size(e, r),
        "proto" => {
            let b = proto_fields(r, true);
            e.raw(&b, json!(format!("proto junk {} bytes", b.len())));
        }
        _ => return false,
    }
    true
}

fn id(e: &mut Encoded, r: &mut Rng, p: &Pools, want: IdKind) {
    let (v, note) = wrong_id(r, p, want);
    e.raw(&v.to_le_bytes(), json!([v, note]));
}
