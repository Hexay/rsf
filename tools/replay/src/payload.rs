//! `payload≠`: per action, ours' and vanilla's RPCs paired by key (`rpc <name>(<role>)`, as `events.rs`) in send
//! order, and the first pair whose argument bytes differ once vanilla's entity/item ids are rewritten to ours
//! (`Remap::map`, both as little-endian u64 and as protobuf varints). The action diff compares keys only, so a
//! wrong field inside a matched RPC was invisible to the gate (clans-roles-s18 #73 client_horseupdate
//! normalVariation, 2026-12-12). docs/net/replay/WIRE-JUDGE.md § payload≠.

use std::collections::HashMap;

use capdiff::names::Names;
use capdiff::session::Session;
use rsf_net::{Direction, Packet};
use serde::Serialize;

use crate::events::Events;
use crate::payload_uids::Uids;
use crate::remap::Remap;

pub struct Rpc {
    pub t: f64,
    pub name: String,
    pub entity: u64,
    pub args: Vec<u8>,
}

/// Every server→client RPC but `events.rs`'s per-frame noise.
pub fn collect(s: &Session, names: &Names) -> Vec<Rpc> {
    s.packets
        .iter()
        .filter(|p| p.dir == Direction::ServerToClient)
        .filter_map(|p| match p.packet() {
            Some(Packet::RpcMessage(r)) => {
                let name = names.get(r.name_id);
                (!crate::events::NOISE.contains(&name.as_str())).then(|| Rpc { t: p.t, name, entity: r.entity, args: r.args.clone() })
            }
            _ => None,
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Diff {
    /// The pair's key, `rpc <name>(<role>)`.
    pub rpc: String,
    /// First differing byte (or the shorter one's length).
    pub offset: usize,
    pub vanilla: Option<u8>,
    pub ours: Option<u8>,
    pub len: (usize, usize),
}

/// One side's window: the RPCs in `[from, to)`, keyed with roles relative to `target`.
pub struct Window<'a> {
    pub rpcs: &'a [Rpc],
    pub events: &'a Events,
    pub span: (f64, f64),
    pub target: Option<u64>,
}

impl Window<'_> {
    fn keyed(&self) -> Vec<(String, &Rpc)> {
        self.rpcs
            .iter()
            .filter(|r| r.t >= self.span.0 && r.t < self.span.1)
            .map(|r| (format!("rpc {}({})", r.name, self.events.role(r.entity, self.target)), r))
            .collect()
    }
}

/// Both sides' RPCs for one life, collected once for all its actions; its uid pairs span the life, so call
/// [`Lives::action`] in send order.
pub struct Lives<'a> {
    van: (Vec<Rpc>, &'a Events),
    ours: (Vec<Rpc>, &'a Events),
    uids: Uids<'a>,
}

impl<'a> Lives<'a> {
    pub fn new(sessions: (&Session, &Session), events: (&'a Events, &'a Events), names: &Names, remap: &'a Remap) -> Self {
        Lives { van: (collect(sessions.0, names), events.0), ours: (collect(sessions.1, names), events.1), uids: Uids::new(remap) }
    }

    /// One action's [`first_diff`]: each side's `(span, target)`.
    pub fn action(&mut self, van: Side, ours: Side) -> Option<Diff> {
        first_diff(&window(&self.van, van), &window(&self.ours, ours), &mut self.uids)
    }
}

/// `((from, to), target)` of one side's window.
pub type Side = ((f64, f64), Option<u64>);

fn window<'b>((rpcs, events): &'b (Vec<Rpc>, &'b Events), (span, target): Side) -> Window<'b> {
    Window { rpcs, events, span, target }
}

/// Ours' id of a vanilla RPC's entity: the own player's, else `Remap`'s; `None` when unmapped.
fn mapped(id: u64, van: &Window, ours: &Window, remap: &Remap) -> Option<u64> {
    if Some(id) == van.events.own { ours.events.own } else { remap.last(id) }
}

/// The first differing pair in vanilla's send order: the n-th occurrence of a key on the same (mapped) entity on
/// each side, or, for an unmapped entity, the n-th of the key alone (several turrets' aimdirs interleave).
pub fn first_diff(van: &Window, ours: &Window, uids: &mut Uids) -> Option<Diff> {
    let remap = uids.remap;
    let mut by_entity: HashMap<(String, u64), Vec<&Rpc>> = HashMap::new();
    let mut by_key: HashMap<String, Vec<&Rpc>> = HashMap::new();
    for (k, r) in ours.keyed() {
        by_entity.entry((k.clone(), r.entity)).or_default().push(r);
        by_key.entry(k).or_default().push(r);
    }
    let mut seen: HashMap<(String, Option<u64>), usize> = HashMap::new();
    for (k, v) in van.keyed() {
        let e = mapped(v.entity, van, ours, remap);
        let pool = match e {
            Some(e) => by_entity.get(&(k.clone(), e)),
            None => by_key.get(&k),
        };
        let n = seen.entry((k.clone(), e)).or_default();
        let Some(o) = pool.and_then(|l| l.get(*n)) else { continue };
        *n += 1;
        let want = uids.rewrite(&v.name, &v.args, &o.args).unwrap_or_else(|| rewrite(&v.args, remap));
        if want != o.args {
            let offset = want.iter().zip(&o.args).position(|(a, b)| a != b).unwrap_or(want.len().min(o.args.len()));
            return Some(Diff {
                rpc: k,
                offset,
                vanilla: want.get(offset).copied(),
                ours: o.args.get(offset).copied(),
                len: (want.len(), o.args.len()),
            });
        }
    }
    None
}

fn varint(mut v: u64) -> Vec<u8> {
    let mut b = Vec::new();
    loop {
        let byte = (v & 0x7f) as u8;
        v >>= 7;
        if v == 0 {
            b.push(byte);
            return b;
        }
        b.push(byte | 0x80);
    }
}

fn replace(hay: &[u8], from: &[u8], to: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(hay.len());
    let mut i = 0;
    while i < hay.len() {
        if hay[i..].starts_with(from) {
            out.extend_from_slice(to);
            i += from.len();
        } else {
            out.push(hay[i]);
            i += 1;
        }
    }
    out
}

/// Ids below it have bytes too common to rewrite blindly.
pub const BLIND_FLOOR: u64 = 1 << 16;

/// Vanilla's args with every mapped id written as ours'. Gotcha: ids under [`BLIND_FLOOR`] are skipped; such a
/// field shows as a difference.
pub fn rewrite(args: &[u8], remap: &Remap) -> Vec<u8> {
    let mut a = args.to_vec();
    for (&v, &o) in remap.map.iter().filter(|(v, o)| v != o && **v >= BLIND_FLOOR) {
        if a.len() >= 8 {
            a = replace(&a, &v.to_le_bytes(), &o.to_le_bytes());
        }
        a = replace(&a, &varint(v), &varint(o));
    }
    a
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn varints_and_le_ids_are_rewritten_before_the_compare() {
        let mut remap = Remap::default();
        remap.map.insert(700_000, 900_000);
        let mut args = 700_000u64.to_le_bytes().to_vec();
        args.extend(varint(700_000));
        let mut want = 900_000u64.to_le_bytes().to_vec();
        want.extend(varint(900_000));
        assert_eq!(rewrite(&args, &remap), want);
        assert_eq!(varint(300), [0xac, 0x02]);
    }

    #[test]
    fn the_nth_rpc_of_a_key_pairs_with_the_nth_and_the_first_bad_byte_is_named() {
        let ev = Events { events: Vec::new(), held: Default::default(), own: Some(1) };
        let rpc = |t: f64, name: &str, args: &[u8]| Rpc { t, name: name.into(), entity: 1, args: args.to_vec() };
        let van = [rpc(0.1, "a", &[1]), rpc(0.2, "b", &[9]), rpc(0.3, "a", &[5, 2])];
        let ours = [rpc(0.1, "b", &[9]), rpc(0.2, "a", &[1]), rpc(0.4, "a", &[5, 0]), rpc(0.5, "c", &[7])];
        let w = |rpcs| Window { rpcs, events: &ev, span: (0.0, 1.0), target: None };
        let remap = Remap::default();
        let d = first_diff(&w(&van), &w(&ours), &mut Uids::new(&remap));
        let want = Diff { rpc: "rpc a(own)".into(), offset: 1, vanilla: Some(2), ours: Some(0), len: (2, 2) };
        assert_eq!(d, Some(want));
        assert_eq!(first_diff(&w(&van[..2]), &w(&ours), &mut Uids::new(&remap)), None);
    }

    #[test]
    fn interleaved_entities_pair_by_mapped_id_and_unmapped_ones_by_key() {
        let ev = Events { events: Vec::new(), held: Default::default(), own: Some(1) };
        let rpc = |t: f64, entity: u64, args: &[u8]| Rpc { t, name: "aim".into(), entity, args: args.to_vec() };
        let van = [rpc(0.1, 100, &[1]), rpc(0.2, 200, &[2]), rpc(0.3, 300, &[3])];
        let ours = [rpc(0.1, 201, &[2]), rpc(0.2, 101, &[1]), rpc(0.3, 999, &[3])];
        let mut remap = Remap::default();
        remap.map.extend([(100, 101), (200, 201)]);
        let w = |rpcs| Window { rpcs, events: &ev, span: (0.0, 1.0), target: None };
        assert_eq!(first_diff(&w(&van[..2]), &w(&ours[..2]), &mut Uids::new(&remap)), None, "turrets 100/200 answer in another order");
        let d = first_diff(&w(&van), &w(&ours), &mut Uids::new(&remap)).map(|d| (d.offset, d.vanilla, d.ours));
        assert_eq!(d, Some((0, Some(3), Some(2))), "unmapped 300 falls back to the key's first of ours");
    }
}
