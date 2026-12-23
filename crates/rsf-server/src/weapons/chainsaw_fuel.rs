//! The chainsaw's fuel moving in and out of the owner's inventory (`DoReload`, `unload_ammo`).

use bevy_ecs::prelude::*;

use super::{Chainsaw, ammo, fields, is_attacking};
use crate::entity::held::{Held, owner_player};
use crate::entity::inventory::{PlayerInventory, server_update};
use crate::entity::network::send_network_update_immediate;
use crate::entity::{NetId, NetIndex};
use crate::guns::ammo::{amount_of, find_items_by_itemid, use_item};
use crate::item::moves::{MAIN, MoveOpts, Moving};
use crate::truth::ItemDefinitions;

fn set_ammo(world: &mut World, w: Entity, n: i32) {
    if let Some(mut s) = world.get_mut::<Chainsaw>(w) {
        s.ammo = n;
    }
}

/// `ReduceAmmo`'s remainder step: whole units burnt and what is left.
pub fn burn(remainder: f32, firing_time: f32) -> (i32, f32) {
    let mut rest = remainder + firing_time;
    if rest < 1.0 {
        return (0, rest);
    }
    let mut n = crate::math::mathf::floor_to_int(rest);
    rest -= n as f32;
    if rest >= 1.0 {
        n += 1;
        rest -= 1.0;
    }
    (n, rest)
}

/// port: Chainsaw.MarkChainsawItemDirty — `GetItem().MarkDirty()`: the item's `ammoCount`
/// (`ammo + 1`, Item.Save) goes out with the container's next update.
#[crate::probe::hit]
pub(super) fn mark_item_dirty(world: &mut World, w: Entity) {
    let n = ammo(world, w).unwrap_or(0);
    let (Some(player), Some(uid)) = (owner_player(world, w), world.get::<Held>(w).map(|h| h.item_uid)) else {
        return;
    };
    let Some(mut inv) = world.get_mut::<PlayerInventory>(player) else { return };
    if let Some((c, i)) = inv.containers.find(uid) {
        inv.containers.0[c].items[i].ammo_count = n + 1;
        inv.containers.0[c].dirty = true;
    }
}

/// `DoReload`'s window: `reloadDuration` × [0.25, 2] after the client's last `Reload` signal.
fn in_reload_window(world: &World, w: Entity, reload_duration: f32) -> bool {
    let now = crate::determinism::start::time(world);
    let since = world.get::<Chainsaw>(w).map_or(now, |s| now - s.last_reload_signal);
    since >= reload_duration * 0.25 && since <= reload_duration * 2.0
}

/// port: Chainsaw.DoReload — not while attacking, only inside the signal window: fuel from the
/// owner's low grade until full, then the item dirtied, an immediate update, the removals and
/// `ServerUpdate`.
#[crate::probe::hit]
pub fn do_reload(world: &mut World, w: Entity) {
    let (Some(player), Some(f)) = (owner_player(world, w), fields(world, w)) else { return };
    let npc = crate::npc::is(world, player);
    if is_attacking(world, w) || !(npc || in_reload_window(world, w, f.reload_duration)) {
        tracing::debug!(target: "rsf_server::validate", "Chainsaw.DoReload: attacking or outside the reload window");
        return;
    }
    let fuel = world.resource::<ItemDefinitions>().by_name(&f.fuel_type).map(|d| d.itemid);
    while let Some(uid) = fuel.and_then(|id| find_items_by_itemid(world, player, id).first().copied()) {
        let (n, have) = (ammo(world, w).unwrap_or(0), amount_of(world, player, uid));
        if n >= f.max_ammo || have <= 0 {
            break;
        }
        let take = (f.max_ammo - n).min(have);
        set_ammo(world, w, n + take);
        use_item(world, player, uid, take);
    }
    mark_item_dirty(world, w);
    send_network_update_immediate(world, w);
    crate::item::removes::do_removes(world);
    server_update(world, player);
}

/// port: Chainsaw.ServerCommand — `unload_ammo`: the fuel into the player's main container, or
/// dropped from the eyes when it doesn't fit.
#[crate::probe::hit]
pub fn server_command(world: &mut World, player: Entity, uid: u64, command: &str) {
    if command != "unload_ammo" {
        return;
    }
    let held = world.get::<PlayerInventory>(player).and_then(|i| i.containers.item(uid)).map_or(0, |i| i.held_entity);
    let Some(w) = world.resource::<NetIndex>().0.get(&NetId(held)).copied() else { return };
    let (Some(n), Some(f)) = (ammo(world, w), fields(world, w)) else { return };
    if n <= 0 {
        return;
    }
    set_ammo(world, w, 0);
    mark_item_dirty(world, w);
    send_network_update_immediate(world, w);
    let Some(itemid) = world.resource::<ItemDefinitions>().by_name(&f.fuel_type).map(|d| d.itemid) else { return };
    let Some(item) = crate::gather::give::create(world, itemid, n) else { return };
    let rest = world.resource_scope(|world, defs: Mut<ItemDefinitions>| {
        let mut inv = world.get_mut::<PlayerInventory>(player)?;
        inv.containers.move_to_container(&defs, Moving::Loose(item), MAIN, -1, MoveOpts::default()).err()
    });
    if let Some(item) = rest {
        let at = crate::entity::bounds::eyes_position(world, player).into();
        let v = crate::item_physics::velocity::player_drop(world, player);
        crate::entity::world_item::drop_moving(world, item, at, v);
    }
    mark_item_dirty(world, w);
}
