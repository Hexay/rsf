//! `PlayerInventory.MoveItem` of an item in the open box to a container that is no top one of the
//! player's: inside one of the player's items (a gun's mods), or the box's own and those in its items.

use bevy_ecs::prelude::*;

use super::held_parent;
use super::nested_move::{Move, mods_changed, places, push_out_conflicting, shift};
use super::rpc_inventory::reparented;
use super::{NetId, NetIds, NetIndex};
use crate::entity::inventory::PlayerInventory;
use crate::item::moves::Containers;
use crate::item::container::Accept;
use crate::item::{Item, ItemContainer};
use crate::loot::{nested, source};
use crate::truth::ItemDefinitions;

/// The box's container and the player's top one that holds `to` (none: `to` is in the box) as one
/// tree, [`shift`]'s view.
fn view(world: &World, player: Entity, src: Entity, to: u64) -> Option<(Containers, Option<usize>)> {
    let root = source::get(world, player, src)?;
    let cs = &world.get::<PlayerInventory>(player)?.containers;
    let none = || ItemContainer::server_initialize(0, 0, 0, 0, Accept::Any);
    if nested::container(root, to).is_some() {
        return Some((Containers([root.clone(), none(), none()]), None));
    }
    let top = cs.0.iter().position(|c| nested::container(c, to).is_some())?;
    Some((Containers([root.clone(), cs.0[top].clone(), none()]), Some(top)))
}

/// Moves `m.uid` (`item`) out of `src`'s container `m.from`; false: `m.to` is neither the box's nor the player's.
pub fn run(world: &mut World, player: Entity, src: Entity, m: &Move, item: &Item) -> bool {
    let Some((mut cs, top)) = view(world, player, src, m.to) else { return false };
    let split = (item.amount > m.amount).then(|| world.resource_mut::<NetIds>().take().0);
    let answer = split.and_then(|_| crate::plugins::stack_hooks::item_split(world, src, item, m.amount));
    let before = places(&cs, m);
    let mut gate = crate::plugins::item_hooks::settle_accept(world, Some(player), |w, gate| {
        shift(w.resource::<ItemDefinitions>(), &mut cs.clone(), m, split, answer.as_ref(), gate);
    });
    shift(world.resource::<ItemDefinitions>(), &mut cs, m, split, answer.as_ref(), &mut gate);
    let after = places(&cs, m);
    let left = nested::item(&cs, m.uid).map_or(0, |i| i.amount);
    if after == before && left == item.amount {
        return true;
    }
    let mut arrived = reparented(&before, &after, m.uid);
    arrived.extend(split.filter(|s| after.iter().any(|a| a.0 == *s)));
    for uid in &arrived {
        if let Some(i) = nested::item_mut(&mut cs, *uid).filter(|i| i.itemid == item.itemid) {
            crate::base::storage::taken_out(world, src, i, Some(*uid) == split);
            if Some(*uid) == split {
                crate::item_create::create_missing_entities(world, i);
            }
        }
    }
    let Containers([root, held, _]) = cs;
    let from_root = root.uid == m.from;
    if let Some(mut l) = source::get_mut(world, player, src) {
        *l = root;
    }
    if let (Some(t), Some(mut inv)) = (top, world.get_mut::<PlayerInventory>(player)) {
        inv.containers.0[t] = held;
    }
    for &uid in &arrived {
        let players = world.get::<PlayerInventory>(player).is_some_and(|i| nested::item(&i.containers, uid).is_some());
        if players && Some(uid) == split {
            held_parent::on_given_to_player(world, player, uid);
        } else if players {
            held_parent::on_taken_to_player(world, player, uid);
        } else {
            entered_box(world, Some(player), src, uid);
        }
    }
    let mut changes = arrived.len();
    if top.is_some() && arrived.contains(&m.uid) {
        changes += push_out_conflicting(world, player, m);
    }
    if m.from != m.to {
        mods_changed(world, player, m.to, changes);
        box_mods_changed(world, player, src, m.from);
        box_mods_changed(world, player, src, m.to);
    }
    if from_root && m.from != m.to {
        crate::base::storage::after_take(world, src, item, split.is_none());
    }
    crate::loot::panel::mark_dirty(world, player);
    true
}

/// `OnParentChanged` of the item `uid`, now in `src`'s container (`looter`'s) or in one of its items.
pub fn entered_box(world: &mut World, looter: Option<Entity>, src: Entity, uid: u64) {
    let owner = source::entity_owner(world, src);
    let Some(root) = source::get(world, looter, src) else { return };
    let Some((holder, mut item)) = find(root, None, uid).map(|(h, i)| (h.cloned(), i.clone())) else { return };
    held_parent::on_entered_loot(world, &mut item, owner.filter(|_| holder.is_none()));
    if let Some(h) = &holder {
        held_parent::parent_to_item(world, h, &item);
        if let Some(on) = super::associated::entity_inside(world, item.itemid, h, owner) {
            super::associated::update_parent(world, &item, Some(on));
        }
    }
    let held = item.held_entity;
    if let Some(mut l) = source::get_mut(world, looter, src)
        && let Some(c) = nested::holder_mut(&mut l, uid)
        && let Some(i) = c.find(uid)
    {
        c.items[i].held_entity = held;
    }
}

/// `uid` in `c` or deeper, with the item it is inside of.
pub(crate) fn find<'a>(c: &'a ItemContainer, holder: Option<&'a Item>, uid: u64) -> Option<(Option<&'a Item>, &'a Item)> {
    let here = c.items.iter().find(|i| i.uid == uid).map(|i| (holder, i));
    here.or_else(|| c.items.iter().find_map(|i| find(i.contents.as_deref()?, Some(i), uid)))
}

/// `BaseProjectile.ModsChanged` of the gun in `src` whose contents are `container`.
pub fn box_mods_changed(world: &mut World, player: Entity, src: Entity, container: u64) {
    fn owner(c: &ItemContainer, uid: u64) -> Option<&Item> {
        c.items.iter().find_map(|i| {
            let inner = i.contents.as_deref()?;
            if inner.uid == uid { Some(i) } else { owner(inner, uid) }
        })
    }
    let held = source::get(world, player, src).and_then(|c| owner(c, container)).map(|i| NetId(i.held_entity));
    if let Some(gun) = held.and_then(|h| world.resource::<NetIndex>().0.get(&h).copied()) {
        crate::guns::mods_changed::mods_changed(world, gun);
    }
}
