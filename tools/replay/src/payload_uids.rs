//! `payload≠` for item RPCs: container and item uids are small (under `payload::rewrite`'s 2^16 floor, so a byte
//! search would hit unrelated fields), so vanilla's args are decoded and their uids and entity ids mapped field by
//! field, then re-encoded. Without it ~1,450 updateditemcontainer actions differed at the container uid (offsets 7
//! and 9, 2026-12-13). Uids no client message names (server-created items) are paired by `Uids`.

use std::collections::{HashMap, HashSet};

use rsf_proto::generated::protobuf::{Item, ItemContainer, PlayerUpdateLoot, UpdateItemContainer};
use rsf_proto::{Limits, Message};

use crate::payload::BLIND_FLOOR;
use crate::remap::Remap;

/// What a vanilla uid becomes when ours' equal uid is paired with another vanilla uid: equal to no real uid.
const CLASH: u64 = u64::MAX;

/// Vanilla item/container uid → ours', one-to-one over a whole life. Seeded with `Remap::map`'s uids, then learned from
/// each compared pair of item RPCs: containers by index, items by slot and itemid. A pair that would break the
/// bijection is never learned, so its uid keeps differing; a wrong item in the right slot (other itemid) never pairs.
pub struct Uids<'a> {
    pub remap: &'a Remap,
    /// Ours' ids of `Remap::map`'s settled pairs.
    settled: HashSet<u64>,
    van: HashMap<u64, u64>,
    ours: HashMap<u64, u64>,
}

impl<'a> Uids<'a> {
    pub fn new(remap: &'a Remap) -> Self {
        let mut seed: Vec<(u64, u64)> = remap.map.iter().filter(|(v, _)| remap.uids.contains(v)).map(|(&v, &o)| (v, o)).collect();
        seed.sort_unstable();
        let mut u = Uids { remap, settled: remap.map.values().copied().collect(), van: HashMap::new(), ours: HashMap::new() };
        seed.into_iter().for_each(|(v, o)| u.pair(v, o));
        u
    }

    /// Vanilla's `updateditemcontainer` / `updateitem` / `updateloot` args with ours' ids, after learning pairs from
    /// ours' `theirs`; `None` for other RPCs, or when the args don't round-trip through our codec unchanged (then the
    /// byte rewrite stands, so nothing is hidden by a lossy decode).
    pub fn rewrite(&mut self, name: &str, args: &[u8], theirs: &[u8]) -> Option<Vec<u8>> {
        match name {
            "updateditemcontainer" => {
                let mut u = exact::<UpdateItemContainer>(args)?;
                let o = UpdateItemContainer::decode(theirs, Limits::NONE).unwrap_or_default();
                self.containers(&mut u.container, &o.container);
                u.to_bytes().ok()
            }
            "updateitem" => {
                let mut i = exact::<Item>(args)?;
                let o = Item::decode(theirs, Limits::NONE).ok();
                if let Some(o) = &o {
                    self.learn_item(&i, o);
                }
                self.item(&mut i, o.as_ref());
                i.to_bytes().ok()
            }
            "updateloot" => {
                let mut l = exact::<PlayerUpdateLoot>(args)?;
                let o = PlayerUpdateLoot::decode(theirs, Limits::NONE).unwrap_or_default();
                self.containers(&mut l.containers, &o.containers);
                // Never learned here: the message doesn't show the source item's itemid.
                l.item_id.0 = self.uid(l.item_id.0);
                if l.entity_id.0 >= BLIND_FLOOR {
                    l.entity_id.0 = self.net(l.entity_id.0);
                }
                l.to_bytes().ok()
            }
            // item uid; belt slot, item uid
            "setclientplayer" => self.raw_uid(args, 0),
            "setactivebeltslot" => self.raw_uid(args, 4),
            _ => None,
        }
    }

    fn raw_uid(&self, args: &[u8], at: usize) -> Option<Vec<u8>> {
        let v = u64::from_le_bytes(args.get(at..at + 8)?.try_into().ok()?);
        let mut out = args.to_vec();
        out[at..at + 8].copy_from_slice(&self.uid(v).to_le_bytes());
        Some(out)
    }

    fn pair(&mut self, v: u64, o: u64) {
        if v != 0 && o != 0 && !self.van.contains_key(&v) && !self.ours.contains_key(&o) {
            self.van.insert(v, o);
            self.ours.insert(o, v);
        }
    }

    /// Learns from every pair before any uid is mapped.
    fn containers(&mut self, van: &mut [ItemContainer], ours: &[ItemContainer]) {
        van.iter().zip(ours).for_each(|(v, o)| self.learn_container(v, o));
        for (i, c) in van.iter_mut().enumerate() {
            self.container(c, ours.get(i));
        }
    }

    fn learn_container(&mut self, v: &ItemContainer, o: &ItemContainer) {
        self.pair(v.uid.0, o.uid.0);
        for vi in &v.contents {
            if let Some(oi) = in_slot(o, vi.slot) {
                self.learn_item(vi, oi);
            }
        }
    }

    fn learn_item(&mut self, v: &Item, o: &Item) {
        if v.itemid != o.itemid || v.slot != o.slot {
            return;
        }
        self.pair(v.uid.0, o.uid.0);
        if let (Some(vc), Some(oc)) = (&v.contents, &o.contents) {
            self.learn_container(vc, oc);
        }
    }

    fn uid(&self, v: u64) -> u64 {
        match self.van.get(&v) {
            Some(&o) => o,
            None if v != 0 && self.ours.contains_key(&v) => CLASH,
            None => v,
        }
    }

    /// Entity net ids: only `Remap::map`'s settled pairs. Gotcha: uids and net ids share its key space.
    fn net(&self, v: u64) -> u64 {
        match self.remap.map.get(&v) {
            Some(&o) if v != 0 && !self.remap.uids.contains(&v) => o,
            _ => v,
        }
    }

    /// Ours' held entity id where no settled pair names either side and it is as far from its item's paired uid as
    /// vanilla's: made at the same step, only the id counter drifted.
    fn held(&self, v: &Item, o: Option<&Item>) -> u64 {
        let (vh, vu) = (v.held_entity.0, v.uid.0);
        let in_step = |oh: u64, ou: u64| {
            vh != 0 && oh != 0 && self.van.get(&vu) == Some(&ou) && oh.wrapping_sub(ou) == vh.wrapping_sub(vu)
        };
        match o.map(|o| (o.held_entity.0, o.uid.0)) {
            Some((oh, ou)) if in_step(oh, ou) && !self.remap.map.contains_key(&vh) && !self.settled.contains(&oh) => oh,
            _ => self.net(vh),
        }
    }

    fn container(&self, c: &mut ItemContainer, ours: Option<&ItemContainer>) {
        c.uid.0 = self.uid(c.uid.0);
        for i in &mut c.contents {
            let o = ours.and_then(|o| in_slot(o, i.slot));
            self.item(i, o);
        }
    }

    fn item(&self, i: &mut Item, ours: Option<&Item>) {
        let held = self.held(i, ours);
        i.uid.0 = self.uid(i.uid.0);
        (i.world_entity.0, i.held_entity.0) = (self.net(i.world_entity.0), held);
        if let Some(c) = &mut i.contents {
            self.container(c, ours.and_then(|o| o.contents.as_deref()));
        }
    }
}

fn in_slot(c: &ItemContainer, slot: i32) -> Option<&Item> {
    c.contents.iter().find(|i| i.slot == slot)
}

fn exact<M: Message>(args: &[u8]) -> Option<M> {
    let m = M::decode(args, Limits::NONE).ok()?;
    (m.to_bytes().ok()? == args).then_some(m)
}

#[cfg(test)]
#[path = "payload_uids_tests.rs"]
mod tests;
