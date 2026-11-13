//! LiquidContainer's one inventory, held twice: rsf-io's `Liquid::item` and the entity's
//! `LootInventory` slot 0. The graph's changes are written out after every graph call
//! ([`write_back`], from `flush`; a new item takes its uid there); player moves (looting,
//! drinking, jugs) reach the graph per frame ([`poll`] → `liquid::set_item`). Vanilla does both
//! inline on its one ItemContainer.

use bevy_ecs::prelude::*;
use rsf_io::kind::Kind;

use super::{IoState, with_io};
use crate::loot::LootInventory;
use crate::truth::ItemDefinitions;

type Slot = Option<(String, i32)>;

/// `inventory.itemList[0]` as (shortname, amount).
pub fn slot0(world: &World, e: Entity) -> Slot {
    let c = &world.get::<LootInventory>(e)?.0;
    let item = c.slot(0).map(|i| &c.items[i])?;
    let def = world.resource::<ItemDefinitions>().get(item.itemid)?;
    Some((def.shortname.clone(), item.amount))
}

/// The graph's liquid as the node is created: a loaded inventory as it stands (no callbacks);
/// a fresh one's `startingAmount` item is returned for `ServerInit`'s `AddItem`
/// ([`server_init`]).
pub fn seed(world: &World, e: Entity, kind: &mut Kind, restored: bool) -> Slot {
    let Kind::Liquid(x) = kind else { return None };
    let slot = slot0(world, e);
    if restored {
        x.item = slot.map(|(short, amount)| rsf_io::liquid::Item { short, amount, removing: false });
        return None;
    }
    slot
}

/// port: LiquidContainer.ServerInit — the `startingAmount` item arrives
/// (`OnItemAddedOrRemoved`), then the autofill targets are found at once.
#[crate::probe::hit]
pub fn server_init(io: &mut rsf_io::graph::Io, id: u64, start: Slot) {
    if start.is_some() {
        rsf_io::liquid::set_item(io, id, start);
    }
    let x = rsf_io::liquid::l(io, id);
    if x.autofill_outputs && x.item.is_some() {
        rsf_io::liquid_push::update_push_liquid_targets(io, id);
    }
}

/// The liquid nodes the last graph call changed, their dirty mark cleared.
pub fn take_dirty(s: &mut IoState) -> Vec<(Entity, Slot)> {
    let mut out = Vec::new();
    for n in s.io.nodes.values_mut() {
        if let Kind::Liquid(x) = &mut n.kind
            && std::mem::take(&mut x.dirty)
            && let Some(&e) = s.ents.get(&n.id)
        {
            out.push((e, x.item.as_ref().map(|i| (i.short.clone(), i.amount))));
        }
    }
    out
}

/// Slot 0 of each container made what the graph holds.
pub fn write_back(world: &mut World, dirty: Vec<(Entity, Slot)>) {
    for (e, want) in dirty {
        if world.get_entity(e).is_err() || slot0(world, e) == want {
            continue;
        }
        let itemid = want.as_ref().and_then(|(s, _)| world.resource::<ItemDefinitions>().by_name(s).map(|d| d.itemid));
        let create = {
            let Some(mut inv) = world.get_mut::<LootInventory>(e) else { continue };
            let c = &mut inv.0;
            c.dirty = true;
            let cur = c.slot(0);
            match (cur, &want, itemid) {
                (Some(i), Some((_, amount)), Some(id)) if c.items[i].itemid == id => {
                    c.items[i].amount = *amount;
                    None
                }
                _ => {
                    if let Some(i) = cur {
                        let uid = c.items[i].uid;
                        let _ = c.remove(uid);
                    }
                    want.as_ref().zip(itemid).map(|((_, amount), id)| (id, *amount))
                }
            }
        };
        if let Some((id, amount)) = create
            && let Some(mut item) = crate::item_create::create(world, id, amount)
            && let Some(mut inv) = world.get_mut::<LootInventory>(e)
        {
            item.position = 0;
            let _ = inv.0.insert(item);
        }
        super::fuse::mark_looters(world, e);
    }
}

/// Per frame, before the IO queues: a container whose slot 0 changed outside the graph tells it.
pub fn poll(world: &mut World) {
    let nodes: Vec<(u64, Entity, Slot)> = {
        let s = world.resource::<IoState>();
        s.io.nodes
            .values()
            .filter_map(|n| match &n.kind {
                Kind::Liquid(x) if !x.item.as_ref().is_some_and(|i| i.removing) => {
                    Some((n.id, *s.ents.get(&n.id)?, x.item.as_ref().map(|i| (i.short.clone(), i.amount))))
                }
                _ => None,
            })
            .collect()
    };
    for (id, e, had) in nodes {
        let has = slot0(world, e);
        if has != had {
            with_io(world, |io| rsf_io::liquid::set_item(io, id, has));
        }
    }
}
