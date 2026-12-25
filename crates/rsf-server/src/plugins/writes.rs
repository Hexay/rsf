//! Plugin writes to entity proxies and item gives, applied after the managed call returned
//! (`effects::apply`). Each goes through the server's own port of the vanilla setter.

use bevy_ecs::prelude::*;
use rsf_plugins::{ContainerSet, EntityWrite, ItemGive, WRITE_FLAGS, WRITE_HEALTH, WRITE_MAGAZINE, WRITE_METABOLISM, WRITE_POSITION};

use crate::combat::corpse::PlayerCorpse;
use crate::entity::player::Player;
use crate::entity::{NetId, NetIndex, NetworkDirty, PositionDirty};
use crate::gather::give::GiveReason;
use crate::item::ItemContainer;
use crate::loot::LootInventory;
use crate::math::Vec3;

pub(super) fn entity(world: &mut World, w: EntityWrite) {
    let Some(e) = world.get_resource::<NetIndex>().and_then(|i| i.0.get(&NetId(w.net_id)).copied()) else { return };
    let player = world.get::<Player>(e).is_some();
    match w.kind {
        // BasePlayer.Teleport for players (unrouted: a field write runs no Harmony patch); a
        // plain `transform.position` set otherwise.
        WRITE_POSITION => {
            let to = Vec3::new(w.value[0], w.value[1], w.value[2]);
            if player {
                crate::entity::antihack::teleport_unrouted(world, e, to);
            } else {
                // TODO(exact): inside ServerMgr's player cycle (autoSyncTransforms off) queries see it from the next sync on
                crate::entity::root_pose::assign_position(world, e, to.into());
                world.entity_mut(e).insert((PositionDirty, NetworkDirty));
            }
        }
        // A player's are its PlayerFlags (`view::info`).
        WRITE_FLAGS if player => {
            if let Some(mut p) = world.get_mut::<Player>(e) {
                p.flags = w.flags;
            }
            world.entity_mut(e).insert(NetworkDirty);
        }
        WRITE_FLAGS => {
            let old = crate::base::flags::get(world, e);
            for bit in (0..32).map(|i| 1i32 << i).filter(|b| (old ^ w.flags) & b != 0) {
                crate::base::flags::set(world, e, bit, w.flags & bit != 0);
            }
        }
        // BaseCombatEntity.SetHealth.
        WRITE_HEALTH => {
            crate::combat::state::set_any_health(world, e, w.value[0]);
            world.entity_mut(e).insert(NetworkDirty);
        }
        // A `MetabolismAttribute.value` field write; the next `SendChangesToClient` sends it.
        WRITE_METABOLISM => {
            if let Some(mut m) = world.get_mut::<crate::metabolism::Metabolism>(e) {
                if let Some(a) = m.all_mut().into_iter().nth(w.flags as usize) {
                    a.value = w.value[0];
                }
                m.dirty = true;
            }
        }
        // A `primaryMagazine.contents` field write: the item's `ammoCount` follows (SetAmmoCount).
        WRITE_MAGAZINE if world.get::<crate::guns::magazine::Magazine>(e).is_some() => {
            crate::guns::magazine::set_ammo_count(world, e, w.flags);
            world.entity_mut(e).insert(NetworkDirty);
        }
        _ => {}
    }
}

/// A plugin's edit of a storage container (`ContainerSet`).
pub(super) fn container(world: &mut World, set: ContainerSet) {
    let (id, slot) = super::view::corpse_slot(set.net_id);
    let Some(e) = world.get_resource::<NetIndex>().and_then(|i| i.0.get(&NetId(id)).copied()) else { return };
    if let Some(k) = slot {
        let Some(mut corpse) = world.entity_mut(e).take::<PlayerCorpse>().filter(|c| k < c.containers.len()) else { return };
        apply_set(world, &mut corpse.containers[k], &set);
        world.entity_mut(e).insert((corpse, NetworkDirty));
        return;
    }
    let Some(LootInventory(mut c)) = world.entity_mut(e).take::<LootInventory>() else { return };
    apply_set(world, &mut c, &set);
    world.entity_mut(e).insert((LootInventory(c), NetworkDirty));
}

/// Items the plugin kept (same uid and item) are updated in place, the rest removed
/// (`Item.Remove`), its new ones created with server uids.
pub(super) fn apply_set(world: &mut World, c: &mut ItemContainer, set: &ContainerSet) {
    let mut old = std::mem::take(&mut c.items);
    for info in &set.items {
        let kept = old.iter().position(|i| i.uid == info.uid && i.itemid == info.item_id).map(|at| old.remove(at));
        let Some(mut item) = kept.or_else(|| crate::item_create::create(world, info.item_id, info.amount)) else { continue };
        (item.amount, item.skin, item.position) = (info.amount, info.skin, info.slot);
        if info.max_condition > 0.0 && item.condition.is_some() {
            item.condition = Some((info.condition, info.max_condition));
        }
        if info.blueprint_target != 0 || info.data_int != 0 || item.instance_data.is_some() {
            let d = item.instance_data.get_or_insert_with(Default::default);
            (d.blueprint_target, d.data_int) = (info.blueprint_target, info.data_int);
        }
        c.items.push(item);
    }
    for item in &old {
        crate::building::pay::remove_item(world, item);
    }
    (c.capacity, c.dirty) = (set.capacity, true);
}

/// port: BasePlayer.GiveItem of the plugin's item (split into max stacks, as `give_split`).
#[crate::probe::hit]
pub(super) fn give(world: &mut World, g: ItemGive) {
    let Some(p) = crate::admin::find_by_id(world, g.user_id) else { return };
    let Some(mut item) = crate::gather::give::create(world, g.item_id, g.amount) else { return };
    item.skin = g.skin;
    let reason = match g.reason {
        1 => GiveReason::ResourceHarvested,
        2 => GiveReason::PickedUp,
        _ => GiveReason::Generic,
    };
    crate::gather::give::give_split(world, p, item, reason, crate::gather::give::GiveOptions::None);
}
