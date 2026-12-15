//! BasePlayer's model-state broadcast and per-tick misc (pings, held entity, weapon-drawn timer)
//! (breadth pass, unwired).

use bevy_ecs::prelude::*;
use rsf_proto::Message;
use rsf_proto::generated::global::ModelState;

use super::player::Player;
use crate::truth::StringPool;

/// `lastModelState`: the copy `SendModelState` compared against; `None` until the first send.
#[derive(Component, Debug, Clone, Default)]
pub struct LastModelState(pub Option<ModelState>);

/// port: BasePlayer.HasModelStateChanged
#[crate::probe::hit]
pub fn has_model_state_changed(world: &World, player: Entity) -> bool {
    let Some(last) = world.get::<LastModelState>(player).and_then(|l| l.0.as_ref()) else { return true };
    // TODO(exact): needs ModelState.Equal (0.001 waterLevel tolerance); proto equality is exact.
    world.get::<Player>(player).is_none_or(|p| p.model_state != *last)
}

/// port: BasePlayer.SendModelState — `OnModelState(modelState)` to the network group on a change (or forced).
#[crate::probe::hit]
pub fn send_model_state(world: &mut World, player: Entity, force: bool) {
    let none = world.get::<LastModelState>(player).is_none_or(|l| l.0.is_none());
    if !(force || none || has_model_state_changed(world, player)) {
        return;
    }
    let Some(ms) = world.get::<Player>(player).map(|p| p.model_state.clone()) else { return };
    world.entity_mut(player).insert(LastModelState(Some(ms.clone())));
    let name = world.resource::<StringPool>().get("OnModelState");
    super::rpc::rpc_to_group(world, player, name, ms.to_bytes().unwrap_or_default());
}

/// `weaponDrawnDuration`.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct WeaponDrawnDuration(pub f32);

/// port: BasePlayer.MarkWeaponDrawnDuration — `SetWeaponDrawnDuration` to the owner when the whole second changes.
#[crate::probe::hit]
pub fn mark_weapon_drawn_duration(world: &mut World, player: Entity, new_duration: f32) {
    let f = world.get::<WeaponDrawnDuration>(player).map_or(0.0, |w| w.0);
    world.entity_mut(player).insert(WeaponDrawnDuration(new_duration));
    if crate::math::mathf::floor_to_int(new_duration) != crate::math::mathf::floor_to_int(f) {
        let (Some(conn), Some(id)) = (super::player_held::connection(world, player), world.get::<super::Networkable>(player).map(|n| n.id)) else {
            return;
        };
        let name = world.resource::<StringPool>().get("SetWeaponDrawnDuration");
        super::rpc::client_rpc(&mut world.resource_mut::<crate::net::Outbox>(), conn, id, name, new_duration.to_le_bytes().to_vec());
    }
}

/// port: BasePlayer.TickPings — every 0.5 s: resource pings, then expiring map pings.
#[crate::probe::hit]
pub fn tick_pings(_world: &mut World, _player: Entity) {
    // TODO(exact): needs `lastTick`, BasePlayer.UpdateResourcePings and `State.pings` (map notes aren't modelled).
}

/// port: BasePlayer.HeldEntityServerTick
#[crate::probe::hit]
pub fn held_entity_server_tick(world: &mut World, player: Entity) {
    let Some(held) = super::player_held::get_held_entity(world, player) else { return };
    super::held_port::server_tick(world, held, player);
    // TODO(exact): `canBeUsedWithShield &&` (no shields: see GetActiveShield); then Shield.ServerTick.
    if let Some(shield) = super::player_held::try_get_active_shield(world, player) {
        super::held_port::server_tick(world, shield, player);
    }
}

/// port: BasePlayer.ServerUpdatePlayerTickMisc — per player: pings (not NPCs), then the held entity's tick.
#[crate::probe::hit]
pub fn server_update_player_tick_misc(world: &mut World, players: &[Entity]) {
    for &p in players {
        if !crate::npc::is(world, p) {
            tick_pings(world, p);
        }
        held_entity_server_tick(world, p);
    }
}
