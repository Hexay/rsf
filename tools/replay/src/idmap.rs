//! `<out>/idmap.json` for the end-of-window world-state diff: vanilla id → ours for every entity
//! (`net`) and item/container (`uid`) the replay paired. See docs/net/REPLAY.md § World-state diff.

use std::collections::{BTreeMap, HashSet};
use std::path::Path;

use rsf_proto::generated::protobuf::{Entity as ProtoEntity, Item as ProtoItem, ItemContainer as ProtoContainer};
use serde::Serialize;
use serde_json::json;

/// How far apart a record no client saw may sit in the two end saves (`remap::NEAR`).
const NEAR: f32 = 2.0;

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
    /// `net` pairs found only across the two end saves (`pair_saved`).
    pub from_saves: usize,
    /// `uid` pairs found only across the two end saves (`pair_saved_items`).
    pub items_from_saves: usize,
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
/// whose parents paired (their positions are parent-local). Returns how many it added.
fn pair_saved(net: &mut BTreeMap<u64, u64>, van: &[ProtoEntity], ours: &[ProtoEntity], loaded: &HashSet<u64>) -> usize {
    let mut taken: HashSet<u64> = net.values().copied().collect();
    let van = recs(van, |u| loaded.contains(&u) || net.contains_key(&u));
    let ours = recs(ours, |u| loaded.contains(&u) || taken.contains(&u));
    let d2 = |a: [f32; 3], b: [f32; 3]| (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f32>();
    let mut added = 0;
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
        if added == before {
            return added;
        }
    }
}

/// The storage-box contents of paired records that no member paired (crate loot no client
/// opened): the container, then items by slot, as the diff compares them (`[@slot]`).
/// Players' and corpses' containers stay out: their uids are the item-uid causes' evidence.
/// Returns how many uids it added.
fn pair_saved_items(net: &BTreeMap<u64, u64>, uid: &mut BTreeMap<u64, u64>, van: &[ProtoEntity], ours: &[ProtoEntity], loaded: &HashSet<u64>) -> usize {
    fn boxes(es: &[ProtoEntity]) -> BTreeMap<u64, &ProtoContainer> {
        es.iter()
            .filter_map(|e| Some((e.base_networkable.as_ref()?.uid.0, e.storage_box.as_ref()?.contents.as_deref()?)))
            .collect()
    }
    let (vb, ob) = (boxes(van), boxes(ours));
    let mut taken: HashSet<u64> = uid.values().copied().collect();
    let before = uid.len();
    let loaded_boxes = vb.keys().filter(|u| loaded.contains(u)).map(|&u| (u, u));
    for (v, o) in net.iter().map(|(&v, &o)| (v, o)).chain(loaded_boxes) {
        if let (Some(c), Some(d)) = (vb.get(&v), ob.get(&o)) {
            pair_container(uid, &mut taken, loaded, c, d);
        }
    }
    uid.len() - before
}

fn pair_container(uid: &mut BTreeMap<u64, u64>, taken: &mut HashSet<u64>, loaded: &HashSet<u64>, v: &ProtoContainer, o: &ProtoContainer) {
    if !loaded.contains(&v.uid.0) && !uid.contains_key(&v.uid.0) && !taken.contains(&o.uid.0) {
        uid.insert(v.uid.0, o.uid.0);
        taken.insert(o.uid.0);
    }
    for i in &v.contents {
        if let Some(j) = o.contents.iter().find(|j| j.slot == i.slot && !loaded.contains(&j.uid.0)) {
            pair_item(uid, taken, loaded, i, j);
        }
    }
}

fn pair_item(uid: &mut BTreeMap<u64, u64>, taken: &mut HashSet<u64>, loaded: &HashSet<u64>, v: &ProtoItem, o: &ProtoItem) {
    if loaded.contains(&v.uid.0) || uid.contains_key(&v.uid.0) || taken.contains(&o.uid.0) {
        return;
    }
    uid.insert(v.uid.0, o.uid.0);
    taken.insert(o.uid.0);
    if let (Some(c), Some(d)) = (v.contents.as_deref(), o.contents.as_deref()) {
        pair_container(uid, taken, loaded, c, d);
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
        c.from_saves = pair_saved(&mut merged.net, van, ours, loaded);
        c.items_from_saves = pair_saved_items(&merged.net, &mut merged.uid, van, ours, loaded);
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
