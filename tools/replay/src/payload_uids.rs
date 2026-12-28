//! `payload≠` for item RPCs: container and item uids are small (under `payload::rewrite`'s 2^16 floor, so a byte
//! search would hit unrelated fields), so vanilla's args are decoded and their uids and entity ids mapped field by
//! field, then re-encoded. Without it ~1,450 updateditemcontainer actions differed at the container uid (offsets 7
//! and 9, 2026-12-13). Uids no client message names (server-created items) are paired by `Uids`.

use std::collections::HashMap;

use rsf_proto::generated::protobuf::{Item, ItemContainer, UpdateItemContainer};
use rsf_proto::{Limits, Message};

use crate::remap::Remap;

/// What a vanilla uid becomes when ours' equal uid is paired with another vanilla uid: equal to no real uid.
const CLASH: u64 = u64::MAX;

/// Vanilla item/container uid → ours', one-to-one over a whole life. Seeded with `Remap::map`'s uids, then learned from
/// each compared pair of item RPCs: containers by index, items by slot and itemid. A pair that would break the
/// bijection is never learned, so its uid keeps differing; a wrong item in the right slot (other itemid) never pairs.
pub struct Uids<'a> {
    pub remap: &'a Remap,
    van: HashMap<u64, u64>,
    ours: HashMap<u64, u64>,
}

impl<'a> Uids<'a> {
    pub fn new(remap: &'a Remap) -> Self {
        let mut seed: Vec<(u64, u64)> = remap.map.iter().filter(|(v, _)| remap.uids.contains(v)).map(|(&v, &o)| (v, o)).collect();
        seed.sort_unstable();
        let mut u = Uids { remap, van: HashMap::new(), ours: HashMap::new() };
        seed.into_iter().for_each(|(v, o)| u.pair(v, o));
        u
    }

    /// Vanilla's `updateditemcontainer` / `updateitem` args with ours' ids, after learning pairs from ours' `theirs`;
    /// `None` for other RPCs, or when the args don't round-trip through our codec unchanged (then the byte rewrite
    /// stands, so nothing is hidden by a lossy decode).
    pub fn rewrite(&mut self, name: &str, args: &[u8], theirs: &[u8]) -> Option<Vec<u8>> {
        match name {
            "updateditemcontainer" => {
                let mut u = exact::<UpdateItemContainer>(args)?;
                if let Ok(o) = UpdateItemContainer::decode(theirs, Limits::NONE) {
                    u.container.iter().zip(&o.container).for_each(|(v, o)| self.learn_container(v, o));
                }
                u.container.iter_mut().for_each(|c| self.container(c));
                u.to_bytes().ok()
            }
            "updateitem" => {
                let mut i = exact::<Item>(args)?;
                if let Ok(o) = Item::decode(theirs, Limits::NONE) {
                    self.learn_item(&i, &o);
                }
                self.item(&mut i);
                i.to_bytes().ok()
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

    fn learn_container(&mut self, v: &ItemContainer, o: &ItemContainer) {
        self.pair(v.uid.0, o.uid.0);
        for vi in &v.contents {
            if let Some(oi) = o.contents.iter().find(|oi| oi.slot == vi.slot) {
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

    fn container(&self, c: &mut ItemContainer) {
        c.uid.0 = self.uid(c.uid.0);
        c.contents.iter_mut().for_each(|i| self.item(i));
    }

    fn item(&self, i: &mut Item) {
        i.uid.0 = self.uid(i.uid.0);
        (i.world_entity.0, i.held_entity.0) = (self.net(i.world_entity.0), self.net(i.held_entity.0));
        if let Some(c) = &mut i.contents {
            self.container(c);
        }
    }
}

fn exact<M: Message>(args: &[u8]) -> Option<M> {
    let m = M::decode(args, Limits::NONE).ok()?;
    (m.to_bytes().ok()? == args).then_some(m)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One container `cuid` holding `(uid, itemid, slot)` items.
    fn update(cuid: u64, items: &[(u64, i32, i32)]) -> Vec<u8> {
        let mut c = ItemContainer::default();
        c.uid.0 = cuid;
        for &(uid, itemid, slot) in items {
            let mut it = Item { itemid, slot, amount: 5, ..Default::default() };
            it.uid.0 = uid;
            it.held_entity.0 = 5;
            c.contents.push(it);
        }
        UpdateItemContainer { r#type: 1, container: vec![c] }.to_bytes().unwrap_or_default()
    }

    fn same(u: &mut Uids, van: &[u8], ours: &[u8]) -> bool {
        u.rewrite("updateditemcontainer", van, ours).as_deref() == Some(ours)
    }

    #[test]
    fn a_raw_item_uid_is_mapped_at_its_offset() {
        let mut remap = Remap::default();
        remap.map.insert(9, 11);
        remap.uids.insert(9);
        let mut u = Uids::new(&remap);
        let slot_then = |uid: u64| [&9i32.to_le_bytes()[..], &uid.to_le_bytes()].concat();
        assert_eq!(u.rewrite("setactivebeltslot", &slot_then(9), &[]), Some(slot_then(11)));
        assert_eq!(u.rewrite("setclientplayer", &9u64.to_le_bytes(), &[]), Some(11u64.to_le_bytes().to_vec()));
    }

    #[test]
    fn a_small_container_uid_and_its_items_are_mapped_field_by_field() {
        let args = update(5, &[(9, 7, 0)]);
        let mut remap = Remap::default();
        remap.map.extend([(5, 300), (9, 11)]);
        remap.uids.extend([5, 9]);
        let mut u = Uids::new(&remap);
        let out = u.rewrite("updateditemcontainer", &args, &[]).and_then(|b| UpdateItemContainer::decode(&b, Limits::NONE).ok());
        let got = out.as_ref().and_then(|u| u.container.first()).map(|c| (c.uid.0, c.contents.first().map(|i| (i.uid.0, i.amount, i.held_entity.0))));
        assert_eq!(got, Some((300, Some((11, 5, 5)))), "amount 5 and net id 5 are not uid 5");
        assert_eq!(u.rewrite("other", &args, &args), None);
    }

    #[test]
    fn server_created_uids_that_pair_one_to_one_are_equal() {
        let remap = Remap::default();
        let mut u = Uids::new(&remap);
        assert!(same(&mut u, &update(40, &[(41, 7, 0), (42, 8, 1)]), &update(70, &[(71, 7, 0), (72, 8, 1)])));
        assert!(same(&mut u, &update(40, &[(42, 8, 0)]), &update(70, &[(72, 8, 0)])), "a moved item keeps its pair");
    }

    #[test]
    fn a_wrong_item_in_the_right_slot_differs() {
        let remap = Remap::default();
        let mut u = Uids::new(&remap);
        assert!(!same(&mut u, &update(40, &[(41, 7, 0)]), &update(70, &[(71, 9, 0)])));
        assert_eq!(u.uid(41), 41, "never paired");
    }

    #[test]
    fn a_pairing_that_breaks_the_bijection_differs() {
        let remap = Remap::default();
        let mut u = Uids::new(&remap);
        assert!(same(&mut u, &update(40, &[(41, 7, 0)]), &update(70, &[(71, 7, 0)])));
        assert!(!same(&mut u, &update(40, &[(41, 7, 0)]), &update(70, &[(73, 7, 0)])), "vanilla 41 is ours' 71, not 73");
        assert!(!same(&mut u, &update(40, &[(43, 7, 0)]), &update(70, &[(71, 7, 0)])), "ours' 71 is vanilla 41's");
        assert!(!same(&mut u, &update(40, &[(71, 7, 0)]), &update(70, &[(71, 7, 0)])), "equal bytes, but 71 is vanilla 41's");
    }
}
