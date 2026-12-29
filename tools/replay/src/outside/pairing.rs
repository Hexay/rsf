//! Which unjudged packets have a counterpart on the other side: per stretch between two actions, as multisets of
//! (kind, entity). No time tolerance.

use super::gather::{Class, Raw};
use crate::paired::Pairs;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fate {
    Paired,
    Only,
    Shifted,
    Unpaired,
}

/// Each event's entity as vanilla's id (0: none), per side; `None`: it has no counterpart.
pub fn ids(raw: &Raw, pairs: &Pairs) -> [Vec<Option<u64>>; 2] {
    let own = [raw.sides[0].own, raw.sides[1].own];
    let vanilla = |id: u64| match id {
        0 => Some(0),
        _ if Some(id) == own[0] => own[1].and(Some(id)),
        _ => pairs.ours(id).map(|_| id),
    };
    let ours = |id: u64| match id {
        0 => Some(0),
        _ if Some(id) == own[1] => own[0],
        _ => pairs.vanilla(id),
    };
    [raw.sides[0].evs.iter().map(|e| vanilla(e.id)).collect(), raw.sides[1].evs.iter().map(|e| ours(e.id)).collect()]
}

/// An event's place: which side's list it is in, and where.
#[derive(Clone, Copy)]
struct Item {
    slot: (u32, u64),
    stretch: u32,
    judged: bool,
    side: usize,
    i: usize,
}

/// Judged events take part so that a left-over of a window can be a neighbour's counterpart; their own fate is
/// align.rs' business. Of several equal events the later ones are left over.
pub fn fates(raw: &Raw, ids: &[Vec<Option<u64>>; 2]) -> [Vec<Fate>; 2] {
    let mut out = [vec![Fate::Unpaired; ids[0].len()], vec![Fate::Unpaired; ids[1].len()]];
    let mut items = Vec::new();
    for (side, s) in raw.sides.iter().enumerate() {
        for (i, (e, id)) in s.evs.iter().zip(&ids[side]).enumerate() {
            if let (Some(id), true) = (id, e.class != Class::Ambient) {
                items.push(Item { slot: (e.kind, *id), stretch: e.stretch, judged: e.class == Class::Judged, side, i });
            }
        }
    }
    items.sort_unstable_by_key(|x| (x.slot, x.stretch, x.judged, x.side, x.i));
    for group in items.chunk_by(|a, b| a.slot == b.slot) {
        let mut rest = [Vec::new(), Vec::new()];
        for bucket in group.chunk_by(|a, b| (a.stretch, a.judged) == (b.stretch, b.judged)) {
            let (van, ours) = bucket.split_at(bucket.partition_point(|x| x.side == 0));
            let n = van.len().min(ours.len());
            for x in van[..n].iter().chain(&ours[..n]) {
                out[x.side][x.i] = Fate::Paired;
            }
            rest[0].extend_from_slice(&van[n..]);
            rest[1].extend_from_slice(&ours[n..]);
        }
        shifted(&rest, &mut out);
    }
    out
}

/// Left-overs at most one stretch apart are each other's counterpart, in time order.
fn shifted(rest: &[Vec<Item>; 2], out: &mut [Vec<Fate>; 2]) {
    let (mut v, mut o) = (rest[0].iter().peekable(), rest[1].iter().peekable());
    rest.iter().flatten().for_each(|x| out[x.side][x.i] = Fate::Only);
    while let (Some(a), Some(b)) = (v.peek(), o.peek()) {
        if a.stretch.abs_diff(b.stretch) <= 1 {
            out[0][a.i] = Fate::Shifted;
            out[1][b.i] = Fate::Shifted;
            v.next();
            o.next();
        } else if a.stretch < b.stretch {
            v.next();
        } else {
            o.next();
        }
    }
}
