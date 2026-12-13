//! `payload≠` for item RPCs: container and item uids are small (under `payload::rewrite`'s 2^16 floor, so a byte
//! search would hit unrelated fields), so vanilla's args are decoded and their uids and entity ids mapped field by
//! field, then re-encoded. Without it ~1,450 updateditemcontainer actions differed at the container uid (offsets 7
//! and 9, 2026-12-13).

use rsf_proto::generated::protobuf::{Item, ItemContainer, UpdateItemContainer};
use rsf_proto::{Limits, Message};

use crate::remap::Remap;

/// Vanilla's `updateditemcontainer` / `updateitem` args with ours' ids; `None` for other RPCs, or when the args don't
/// round-trip through our codec unchanged (then the byte rewrite stands, so nothing is hidden by a lossy decode).
pub fn rewrite(name: &str, args: &[u8], remap: &Remap) -> Option<Vec<u8>> {
    let ids = Ids(remap);
    match name {
        "updateditemcontainer" => {
            let mut u = exact::<UpdateItemContainer>(args)?;
            u.container.iter_mut().for_each(|c| ids.container(c));
            u.to_bytes().ok()
        }
        "updateitem" => {
            let mut i = exact::<Item>(args)?;
            ids.item(&mut i);
            i.to_bytes().ok()
        }
        _ => None,
    }
}

fn exact<M: Message>(args: &[u8]) -> Option<M> {
    let m = M::decode(args, Limits::NONE).ok()?;
    (m.to_bytes().ok()? == args).then_some(m)
}

/// Only `Remap::map`'s settled pairs, as the byte rewrite. Gotcha: uids and net ids share its key space.
struct Ids<'a>(&'a Remap);

impl Ids<'_> {
    fn get(&self, v: u64, uid: bool) -> u64 {
        match self.0.map.get(&v) {
            Some(&o) if v != 0 && self.0.uids.contains(&v) == uid => o,
            _ => v,
        }
    }

    fn container(&self, c: &mut ItemContainer) {
        c.uid.0 = self.get(c.uid.0, true);
        c.contents.iter_mut().for_each(|i| self.item(i));
    }

    fn item(&self, i: &mut Item) {
        i.uid.0 = self.get(i.uid.0, true);
        (i.world_entity.0, i.held_entity.0) = (self.get(i.world_entity.0, false), self.get(i.held_entity.0, false));
        if let Some(c) = &mut i.contents {
            self.container(c);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_small_container_uid_and_its_items_are_mapped_field_by_field() {
        let mut u = UpdateItemContainer { r#type: 1, ..Default::default() };
        let mut c = ItemContainer::default();
        c.uid.0 = 5;
        let mut it = Item { itemid: 7, amount: 5, ..Default::default() };
        it.uid.0 = 9;
        it.held_entity.0 = 5;
        c.contents.push(it);
        u.container.push(c);
        let args = u.to_bytes().unwrap_or_default();
        let mut remap = Remap::default();
        remap.map.extend([(5, 300), (9, 11)]);
        remap.uids.extend([5, 9]);
        let out = rewrite("updateditemcontainer", &args, &remap).and_then(|b| UpdateItemContainer::decode(&b, Limits::NONE).ok());
        let got = out.as_ref().and_then(|u| u.container.first()).map(|c| (c.uid.0, c.contents.first().map(|i| (i.uid.0, i.amount, i.held_entity.0))));
        assert_eq!(got, Some((300, Some((11, 5, 5)))), "amount 5 and net id 5 are not uid 5");
        assert_eq!(rewrite("other", &args, &remap), None);
    }
}
