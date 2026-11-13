//! Plugin writes to entity proxies and item gives, applied after the managed call returned
//! (`effects::apply`). Each goes through the server's own port of the vanilla setter.

use bevy_ecs::prelude::*;
use rsf_plugins::{EntityWrite, ItemGive, WRITE_FLAGS, WRITE_HEALTH, WRITE_METABOLISM, WRITE_POSITION};

use crate::entity::player::Player;
use crate::entity::{NetId, NetIndex, NetworkDirty, PositionDirty, Transform};
use crate::gather::give::GiveReason;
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
            } else if let Some(mut tf) = world.get_mut::<Transform>(e) {
                tf.position = to;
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
        _ => {}
    }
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
    crate::gather::give::give_split(world, p, item, reason);
}
