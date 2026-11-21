//! `<out>/idmap.json` for the end-of-window world-state diff: vanilla id → ours for every entity
//! (`net`) and item/container (`uid`) the replay paired. See docs/net/replay/STATEDIFF.md § World-state diff.

use std::collections::{BTreeMap, HashSet};
use std::path::Path;

use rsf_proto::generated::protobuf::{Entity as ProtoEntity, Item as ProtoItem, ItemContainer as ProtoContainer};
use serde::Serialize;
use serde_json::json;

/// How far apart a record no client saw may sit in the two end saves (`remap::NEAR`).
const NEAR: f32 = 2.0;
/// How far a corpse's ragdoll may drift from its pair's (`pair_corpses_in_order`): one that died
/// at the origin falls ~40 m, 9 m apart (hunt-15 s8).
const NEAR_CORPSE: f32 = 16.0;
/// How far a burst's median may lie from its pair's (`Order::Bursts`).
const NEAR_BURST: f32 = 64.0;

#[derive(Debug, Default)]
pub struct IdPairs {
    pub net: BTreeMap<u64, u64>,
    pub uid: BTreeMap<u64, u64>,
}

#[derive(Debug, Default, Serialize, PartialEq, Eq)]
pub struct Counts {
    pub net: usize,
    pub uid: usize,
    /// Members that paired one vanilla id with different ours (the first kept).
    pub conflicts: usize,
    /// `net` pairs found only across the two end saves (`pair_saved`, held entities by `pair_items`).
    pub from_saves: usize,
}

/// Every entity, container and item uid a save holds: ours loads them under the same ids.
pub fn loaded_ids(entities: &[ProtoEntity]) -> HashSet<u64> {
    fn container(out: &mut HashSet<u64>, c: &ProtoContainer) {
        out.insert(c.uid.0);
        for i in &c.contents {
            item(out, i);
        }
    }
    fn item(out: &mut HashSet<u64>, i: &ProtoItem) {
        out.insert(i.uid.0);
        if let Some(c) = i.contents.as_deref() {
            container(out, c);
        }
    }
    let mut out = HashSet::new();
    for e in entities {
        out.extend(e.base_networkable.as_ref().map(|n| n.uid.0));
        for c in rsf_server::persist::load::containers(e) {
            container(&mut out, c);
        }
        if let Some(i) = e.world_item.as_ref().and_then(|w| w.item.as_deref()) {
            item(&mut out, i);
        }
    }
    out
}

/// One end-save record as `pair_saved` sees it.
struct Rec {
    uid: u64,
    prefab: u32,
    parent: u64,
    pos: [f32; 3],
    owner: u64,
}

fn recs(entities: &[ProtoEntity], skip: impl Fn(u64) -> bool) -> Vec<Rec> {
    entities
        .iter()
        .filter_map(|e| {
            let n = e.base_networkable.as_ref()?;
            let pos = e.base_entity.as_ref().map_or([0.0; 3], |b| [b.pos.x, b.pos.y, b.pos.z]);
            let parent = e.parent.as_ref().map_or(0, |p| p.uid.0);
            let owner = crate::view::corpse_owner(e);
            (!skip(n.uid.0)).then_some(Rec { uid: n.uid.0, prefab: n.prefab_id, parent, pos, owner })
        })
        .collect()
}

/// Window-created records still unpaired — vanilla networked them to no replayed client — paired
/// across the two end saves: same prefab and corpse owner, nearest within `NEAR`; roots first, then children
/// whose parents paired (their positions are parent-local). Held entities are left to `pair_items`:
/// a corpse's have no position. Returns how many it added.
fn pair_saved(net: &mut BTreeMap<u64, u64>, van: &[ProtoEntity], ours: &[ProtoEntity], loaded: &HashSet<u64>) -> usize {
    let mut taken: HashSet<u64> = net.values().copied().collect();
    let held = |side: &[ProtoEntity]| -> HashSet<u64> {
        side.iter().filter(|e| e.held_entity.is_some()).filter_map(|e| e.base_networkable.as_ref()).map(|n| n.uid.0).collect()
    };
    let (van_held, ours_held) = (held(van), held(ours));
    let van = recs(van, |u| loaded.contains(&u) || net.contains_key(&u) || van_held.contains(&u));
    let ours = recs(ours, |u| loaded.contains(&u) || taken.contains(&u) || ours_held.contains(&u));
    let d2 = |a: [f32; 3], b: [f32; 3]| (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f32>();
    let mut added = pair_in_order(net, &mut taken, &van, &ours, Order::Corpses);
    let mut bursts = false;
    loop {
        let before = added;
        for v in &van {
            if net.contains_key(&v.uid) {
                continue;
            }
            let parent = match v.parent {
                0 => 0,
                p => match net.get(&p).copied().or_else(|| loaded.contains(&p).then_some(p)) {
                    Some(o) => o,
                    None => continue,
                },
            };
            let best = ours
                .iter()
                .filter(|o| o.prefab == v.prefab && o.parent == parent && o.owner == v.owner && !taken.contains(&o.uid))
                .map(|o| (o.uid, d2(o.pos, v.pos)))
                .filter(|&(_, d)| d <= NEAR * NEAR)
                .min_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
            if let Some((o, _)) = best {
                net.insert(v.uid, o);
                taken.insert(o);
                added += 1;
            }
        }
        if added == before && !bursts {
            bursts = true;
            added += pair_in_order(net, &mut taken, &van, &ours, Order::Bursts);
        }
        if added == before {
            return added;
        }
    }
}

/// A record's uid and position.
type Spot = (u64, [f32; 3]);

#[derive(Clone, Copy, PartialEq)]
enum Order {
    /// One dead player's root corpses, each within `NEAR_CORPSE`. Bots die on one spot again and
    /// again, and ragdolls drift metres apart: nearest-first crossed two deaths' corpses (hunt-15 s8).
    Corpses,
    /// Two or more ownerless roots of one prefab left after nearest pairing, the two sides'
    /// medians within `NEAR_BURST`: a death's gibs and fireballs (veh27 r1's CH47: ours crashed
    /// ~40 m off, one of vanilla's gibs fell through the world).
    Bursts,
}

/// Unpaired root records of one prefab (and corpse owner), when both saves hold as many: k-th by
/// uid (spawn order) with k-th, near as the kind requires.
fn pair_in_order(net: &mut BTreeMap<u64, u64>, taken: &mut HashSet<u64>, van: &[Rec], ours: &[Rec], order: Order) -> usize {
    let (owned, near) = match order {
        Order::Corpses => (true, NEAR_CORPSE),
        Order::Bursts => (false, NEAR_BURST),
    };
    let group = |side: &[Rec], skip: &dyn Fn(u64) -> bool| {
        let mut g: BTreeMap<(u32, u64), Vec<Spot>> = BTreeMap::new();
        for r in side.iter().filter(|r| (r.owner != 0) == owned && r.parent == 0 && !skip(r.uid)) {
            g.entry((r.prefab, r.owner)).or_default().push((r.uid, r.pos));
        }
        g.values_mut().for_each(|v| v.sort_unstable_by_key(|x| x.0));
        g
    };
    let (vg, og) = (group(van, &|u| net.contains_key(&u)), group(ours, &|u| taken.contains(&u)));
    let mut added = 0;
    for (k, vs) in vg {
        let one_off = order == Order::Bursts && vs.len() < 2;
        let Some(os) = og.get(&k).filter(|os| os.len() == vs.len() && !one_off) else { continue };
        let d2 = |a: [f32; 3], b: [f32; 3]| (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f32>();
        let near = match order {
            Order::Corpses => vs.iter().zip(os).all(|(v, o)| d2(v.1, o.1) <= near * near),
            Order::Bursts => d2(median(&vs), median(os)) <= near * near,
        };
        if !near {
            continue;
        }
        for (v, o) in vs.iter().zip(os) {
            net.insert(v.0, o.0);
            taken.insert(o.0);
            added += 1;
        }
    }
    added
}

/// Per-axis median of `spots`: a piece that fell through the world doesn't move it.
fn median(spots: &[Spot]) -> [f32; 3] {
    std::array::from_fn(|i| {
        let mut a: Vec<f32> = spots.iter().map(|s| s.1[i]).collect();
        a.sort_unstable_by(f32::total_cmp);
        a[a.len() / 2]
    })
}

/// Pairs `v` with `o` unless either is spoken for: already paired, or loaded (its own pair).
fn claim(map: &mut BTreeMap<u64, u64>, taken: &mut HashSet<u64>, loaded: &HashSet<u64>, v: u64, o: u64) -> bool {
    if v == 0 || o == 0 || map.contains_key(&v) || taken.contains(&o) || loaded.contains(&v) || loaded.contains(&o) {
        return false;
    }
    map.insert(v, o);
    taken.insert(o);
    true
}

/// The contents of every paired entity — container by index, item by slot and itemid (storage
/// boxes by slot alone, as the diff compares crate loot), then its held entity and nested
/// container — paired across the two end saves: what no client was shown (a corpse's contents,
/// another player's inventory, unopened crate loot) keeps ours' own uids. Returns the pairs added.
fn pair_items(ids: &mut IdPairs, van: &[ProtoEntity], ours: &[ProtoEntity], loaded: &HashSet<u64>) -> usize {
    let uid_of = |e: &ProtoEntity| e.base_networkable.as_ref().map(|n| n.uid.0);
    let by_uid: BTreeMap<u64, &ProtoEntity> = ours.iter().filter_map(|e| Some((uid_of(e)?, e))).collect();
    let mut taken_uid: HashSet<u64> = ids.uid.values().copied().collect();
    let mut taken_net: HashSet<u64> = ids.net.values().copied().collect();
    let mut items: Vec<(&ProtoItem, &ProtoItem, bool)> = Vec::new();
    let mut work: Vec<(&ProtoContainer, &ProtoContainer, bool)> = Vec::new();
    fn world_item(e: &ProtoEntity) -> Option<&ProtoItem> {
        e.world_item.as_ref().and_then(|w| w.item.as_deref())
    }
    for v in van {
        let Some(vu) = uid_of(v) else { continue };
        let Some(&o) = ids.net.get(&vu).copied().or_else(|| loaded.contains(&vu).then_some(vu)).and_then(|o| by_uid.get(&o)) else {
            continue;
        };
        let (vc, oc) = (rsf_server::persist::load::containers(v), rsf_server::persist::load::containers(o));
        let storage = v.storage_box.is_some() && v.base_player.is_none() && v.lootable_corpse.is_none();
        if vc.len() == oc.len() {
            work.extend(vc.into_iter().zip(oc).map(|(a, b)| (a, b, storage)));
        }
        if let (Some(vi), Some(oi)) = (world_item(v), world_item(o))
            && vi.itemid == oi.itemid
        {
            items.push((vi, oi, false));
        }
    }
    let mut added = 0;
    loop {
        while let Some((vc, oc, storage)) = work.pop() {
            added += usize::from(claim(&mut ids.uid, &mut taken_uid, loaded, vc.uid.0, oc.uid.0));
            for vi in &vc.contents {
                if let Some(oi) = oc.contents.iter().find(|oi| oi.slot == vi.slot && (storage || oi.itemid == vi.itemid)) {
                    items.push((vi, oi, storage));
                }
            }
        }
        let Some((vi, oi, storage)) = items.pop() else { return added };
        added += usize::from(claim(&mut ids.uid, &mut taken_uid, loaded, vi.uid.0, oi.uid.0));
        if vi.itemid == oi.itemid {
            added += usize::from(claim(&mut ids.net, &mut taken_net, loaded, vi.held_entity.0, oi.held_entity.0));
        }
        if let (Some(vc), Some(oc)) = (vi.contents.as_deref(), oi.contents.as_deref()) {
            work.push((vc, oc, storage));
        }
    }
}

/// The members' pairs merged (the first member to pair an id wins), minus identity pairs of ids
/// the window's save held, plus `pair_saved` over `saves` (vanilla's and ours' end records),
/// written to `path`.
pub fn write(path: &Path, members: &[IdPairs], loaded: &HashSet<u64>, saves: Option<(&[ProtoEntity], &[ProtoEntity])>) -> Result<Counts, String> {
    let mut merged = IdPairs::default();
    let mut c = Counts::default();
    for m in members {
        for (side, out) in [(&m.net, &mut merged.net), (&m.uid, &mut merged.uid)] {
            for (&v, &o) in side.iter().filter(|&(v, o)| v != o || !loaded.contains(v)) {
                c.conflicts += usize::from(*out.entry(v).or_insert(o) != o);
            }
        }
    }
    if let Some((van, ours)) = saves {
        let net_before = merged.net.len();
        let mut added = usize::MAX;
        while added != 0 {
            added = pair_items(&mut merged, van, ours, loaded) + pair_saved(&mut merged.net, van, ours, loaded);
        }
        c.from_saves = merged.net.len() - net_before;
    }
    (c.net, c.uid) = (merged.net.len(), merged.uid.len());
    let keyed = |m: &BTreeMap<u64, u64>| m.iter().map(|(v, o)| (v.to_string(), *o)).collect::<BTreeMap<_, _>>();
    let doc = json!({ "identity_for_loaded": true, "net": keyed(&merged.net), "uid": keyed(&merged.uid) });
    crate::write(path, &serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())?)?;
    Ok(c)
}

#[cfg(test)]
#[path = "idmap_tests.rs"]
mod tests;
