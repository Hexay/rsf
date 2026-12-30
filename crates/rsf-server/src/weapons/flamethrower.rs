//! `FlameThrower` (and the military one) on the held entity: its fuel (`ammo`, networked as the
//! primary magazine's contents and mirrored into the item's `ammoCount`), the flame state
//! (`OnFire`) with its `FlameTick` every 0.15 s (`flame_tick`), and the reload/unload of
//! low grade fuel; an NPC owner's `ServerUse` / `ServerReload` (`flame_npc.rs`).
//! The tick's damage, fuel and fireballs time on realtime (`sim::realtime`), its invoke on `Time.time`.

use bevy_ecs::prelude::*;
use rsf_net::{NetReader, RpcMessage};
use rsf_proto::generated::protobuf::{BaseProjectile as ProtoProjectile, Entity as ProtoEntity, Magazine as ProtoMagazine};

use crate::entity::held::{Held, entity_flags, owner_player};
use crate::entity::invoke::{Invoke, cancel, schedule_repeating};
use crate::entity::inventory::{PlayerInventory, server_update};
use crate::entity::network::send_network_update_immediate;
use crate::entity::rpc_server::RpcError;
use crate::entity::{NetId, NetIndex, NetworkDirty, Networkable};
use crate::guns::ammo::{amount_of, find_items_by_itemid, use_item};
use crate::guns::fire::infinite_ammo;
use crate::truth::flamethrower::FlameThrowerFields;
use crate::truth::{ItemDefinitions, Prefabs};

#[path = "flame_tick.rs"]
mod tick;
pub use tick::flame_tick;
#[path = "flame_npc.rs"]
mod npc;
pub use npc::{server_reload, server_use, stop_flame_state, top_up_ammo};

/// `FlameThrower` RPCs.
pub const DO_RELOAD: u32 = 3_381_353_917;
pub const SET_FIRING: u32 = 3_749_570_935;
pub const TOGGLE_PILOT_LIGHT: u32 = 1_057_268_396;
/// `FlameThrower.tickRate`.
pub const TICK_RATE: f32 = 0.15;

#[derive(Component, Debug, Clone)]
pub struct FlameThrower {
    pub ammo: i32,
    ammo_remainder: f32,
    last_flame_tick: f32,
    next_flame_time: f32,
    /// `lastReloadTime` (Time.time).
    last_reload_time: f32,
}

pub fn fields(world: &World, w: Entity) -> Option<FlameThrowerFields> {
    let id = world.get::<Networkable>(w)?.prefab_id;
    world.resource::<Prefabs>().get(id)?.fields.flamethrower.clone()
}

/// A new flamethrower's prefab fuel; a loaded one passes its saved contents.
pub fn server_init(world: &mut World, w: Entity, saved: Option<i32>) {
    let Some(f) = fields(world, w) else { return };
    let ammo = saved.unwrap_or(f.ammo);
    world.entity_mut(w).insert(FlameThrower { ammo, ammo_remainder: 0.0, last_flame_tick: 0.0, next_flame_time: 0.0, last_reload_time: -10.0 });
}

pub fn ammo(world: &World, w: Entity) -> Option<i32> {
    world.get::<FlameThrower>(w).map(|f| f.ammo)
}

fn set_ammo(world: &mut World, w: Entity, ammo: i32) {
    if let Some(mut f) = world.get_mut::<FlameThrower>(w) {
        f.ammo = ammo;
    }
}

/// port: FlameThrower.OnFuelAmountChanged — `GetItem().MarkDirty()`: the item's `ammoCount`
/// (`ammo + 1`) goes out with the container's next update.
#[crate::probe::hit]
fn on_fuel_amount_changed(world: &mut World, w: Entity) {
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

/// `GetOwnerPlayer().IsNpc`.
fn npc_owned(world: &World, w: Entity) -> bool {
    owner_player(world, w).is_some_and(|p| crate::npc::is(world, p))
}

fn infinite(world: &World, w: Entity) -> bool {
    owner_player(world, w).is_some_and(|p| infinite_ammo(world, p))
}

/// port: FlameThrower.ReduceAmmo
#[crate::probe::hit]
fn reduce_ammo(world: &mut World, w: Entity, f: &FlameThrowerFields, firing_time: f32) {
    if infinite(world, w) {
        return;
    }
    let Some(mut s) = world.get_mut::<FlameThrower>(w) else { return };
    s.ammo_remainder += f.fuel_per_sec * firing_time;
    if s.ammo_remainder < 1.0 {
        return;
    }
    let mut n = crate::math::mathf::floor_to_int(s.ammo_remainder);
    s.ammo_remainder -= n as f32;
    if s.ammo_remainder >= 1.0 {
        n += 1;
        s.ammo_remainder -= 1.0;
    }
    s.ammo = (s.ammo - n).max(0);
    on_fuel_amount_changed(world, w);
}

fn flame_on(world: &World, w: Entity) -> bool {
    world.get::<Held>(w).is_some_and(|h| h.flags & entity_flags::ON_FIRE != 0)
}

/// port: FlameThrower.SetFlameState — turning on costs one fuel (an empty one stays off); `OnFire`
/// with `SendNetworkUpdate` on change; on: the first fireball after 1 s (0.4 s for an NPC owner)
/// and `FlameTick` repeating.
#[crate::probe::hit]
pub fn set_flame_state(world: &mut World, w: Entity, mut wants_on: bool) {
    if wants_on {
        let cost = i32::from(!infinite(world, w));
        let n = ammo(world, w).unwrap_or(0);
        set_ammo(world, w, (n - cost).max(0));
        wants_on = ammo(world, w).unwrap_or(0) > 0;
    }
    let Some(mut h) = world.get_mut::<Held>(w) else { return };
    let flags = if wants_on { h.flags | entity_flags::ON_FIRE } else { h.flags & !entity_flags::ON_FIRE };
    if flags != h.flags {
        h.flags = flags;
        world.entity_mut(w).insert(NetworkDirty);
    }
    if !flame_on(world, w) {
        return cancel(world, w, Invoke::FlameTick);
    }
    let now = crate::sim::realtime(world);
    let first =if npc_owned(world, w) { 0.4 } else { 1.0 };
    if let Some(mut s) = world.get_mut::<FlameThrower>(w) {
        s.next_flame_time = now + first;
        s.last_flame_tick = now;
    }
    schedule_repeating(world, w, Invoke::FlameTick, TICK_RATE);
}

/// port: FlameThrower.OnHeldChanged (then AttackEntity's, by the caller)
#[crate::probe::hit]
pub fn on_held_changed(world: &mut World, w: Entity) {
    if world.get::<FlameThrower>(w).is_some() {
        set_flame_state(world, w, false);
    }
}

/// port: FlameThrower.DoReload — fuel from the owner's low grade until full, then an immediate
/// update, the removals, the item dirtied and `ServerUpdate`.
#[crate::probe::hit]
fn do_reload(world: &mut World, w: Entity) {
    let (Some(player), Some(f)) = (owner_player(world, w), fields(world, w)) else { return };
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
    send_network_update_immediate(world, w);
    crate::item::removes::do_removes(world);
    on_fuel_amount_changed(world, w);
    server_update(world, player);
}

/// The `FlameThrower` RPCs (each guarded by `IsActiveItem`, checked by the caller).
/// `TogglePilotLight` sets `On` to itself: nothing changes, nothing is sent.
pub fn on_rpc(world: &mut World, w: Entity, msg: &RpcMessage) -> Result<(), RpcError> {
    match msg.name_id {
        SET_FIRING => {
            let on = NetReader::new(&msg.args).bool().map_err(|_| RpcError::InHandler("SetFiring"))?;
            set_flame_state(world, w, on);
        }
        DO_RELOAD => do_reload(world, w),
        _ => {}
    }
    Ok(())
}

/// port: FlameThrower.ServerCommand — `unload_ammo`: the fuel back to the player.
#[crate::probe::hit]
pub fn server_command(world: &mut World, player: Entity, uid: u64, command: &str) {
    if command != "unload_ammo" {
        return;
    }
    let held = world.get::<PlayerInventory>(player).and_then(|i| i.containers.item(uid)).map_or(0, |i| i.held_entity);
    let Some(w) = world.resource::<NetIndex>().0.get(&NetId(held)).copied() else { return };
    collected_for_crafting(world, player, w);
}

/// port: FlameThrower.CollectedForCrafting — `unload_ammo` wherever the item is; whether there was fuel.
#[crate::probe::hit]
pub fn collected_for_crafting(world: &mut World, player: Entity, w: Entity) -> bool {
    let (Some(n), Some(f)) = (ammo(world, w).filter(|&n| n > 0), fields(world, w)) else { return false };
    set_ammo(world, w, 0);
    on_fuel_amount_changed(world, w);
    send_network_update_immediate(world, w);
    super::fuel_back::give(world, player, &f.fuel_type, n);
    true
}

/// port: FlameThrower.Save — the fuel as the primary magazine's contents, to everyone.
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, msg: &mut ProtoEntity) {
    let Some(n) = ammo(world, e) else { return };
    msg.base_projectile = Some(Box::new(ProtoProjectile {
        primary_magazine: Some(Box::new(ProtoMagazine { capacity: 0, contents: n, ammo_type: 0 })),
    }));
}
