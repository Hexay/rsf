//! BasePlayer's model-state broadcast and per-tick misc (pings, held entity, weapon-drawn timer;
//! breadth pass, unwired).

use bevy_ecs::prelude::*;
use rsf_proto::Message;
use rsf_proto::generated::global::ModelState;

use super::player::{Player, model_flags};
use crate::math::Vec3;
use crate::truth::StringPool;

/// port: ModelState.Equal
#[crate::probe::hit]
pub fn model_state_equal(a: &ModelState, b: &ModelState) -> bool {
    let near = |x: f32, y: f32| !((x - y).abs() > 0.001);
    let v = |a: &rsf_proto::generated::unityengine::Vector3, b: &rsf_proto::generated::unityengine::Vector3| {
        crate::math::unity::eq_v(Vec3::from_proto(a).into(), Vec3::from_proto(b).into())
    };
    a.flags == b.flags
        && near(a.water_level, b.water_level)
        && v(&a.look_dir, &b.look_dir)
        && a.pose_type == b.pose_type
        && a.guide_prefab == b.guide_prefab
        && v(&a.guide_position, &b.guide_position)
        && v(&a.guide_rotation, &b.guide_rotation)
        && a.guide_valid == b.guide_valid
        && near(a.ducking, b.ducking)
}

/// port: BasePlayer.UpdateModelState — alive, not spectating: the player-flag and mount bits.
#[crate::probe::hit]
pub fn update_model_state(world: &World, player: Entity, ms: &mut ModelState) {
    use super::player_flags as pf;
    // TODO(exact): `isInvisible` (not modelled).
    if crate::combat::state::is_dead(world, player) || pf::is_spectating(world, player) {
        return;
    }
    for (bit, on) in [
        (model_flags::SLEEPING, pf::is_sleeping(world, player)),
        (model_flags::MOUNTED, pf::is_mounted(world, player)),
        (model_flags::RAGDOLLING, pf::is_ragdolling(world, player)),
        (model_flags::RELAXED, pf::is_relaxed(world, player)),
        (model_flags::CRAWLING, crate::combat::wounded::is_crawling(world, player)),
        (model_flags::LOADING, pf::is_loading_after_transfer(world, player)),
    ] {
        if on {
            ms.flags |= bit;
        } else {
            ms.flags &= !bit;
        }
    }
}

/// port: BasePlayer.CheckModelState — the finalized tick's model state as `modelState`, with
/// `UpdateModelState` applied.
#[crate::probe::hit]
pub fn check_model_state(world: &World, player: Entity) -> Option<ModelState> {
    let mut ms = world.get::<Player>(player)?.model_state.clone();
    // TODO(exact): `inheritedVelocity` zeroed outside a TriggerForce, and `AntiHack.modelstate`'s
    // ducked restore on TriggeredAntiHack (neither modelled).
    update_model_state(world, player, &mut ms);
    Some(ms)
}

/// port: BasePlayer.HasModelStateChanged
#[crate::probe::hit]
pub fn has_model_state_changed(world: &World, player: Entity) -> bool {
    let Some(last) = world.get::<Player>(player).and_then(|p| p.last_model_state.as_ref()) else { return true };
    model_state(world, player).is_none_or(|ms| !model_state_equal(last, ms))
}

/// `modelState`: as `CheckModelState` last left it (`AntiHack::model_state`).
fn model_state(world: &World, player: Entity) -> Option<&ModelState> {
    world.get::<super::antihack::AntiHack>(player).map(|ah| &ah.model_state)
}

/// port: BasePlayer.SendModelState — `OnModelState(modelState)` to the network group on a change (or forced).
#[crate::probe::hit]
pub fn send_model_state(world: &mut World, player: Entity, force: bool) {
    let none = world.get::<Player>(player).is_none_or(|p| p.last_model_state.is_none());
    if !(force || none || has_model_state_changed(world, player)) {
        return;
    }
    let Some(ms) = model_state(world, player).cloned() else { return };
    if let Some(mut p) = world.get_mut::<Player>(player) {
        p.last_model_state = Some(ms.clone());
    }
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
    if super::player_held::get_held_entity(world, player).is_some() {
        // TODO(exact): needs HeldEntity.ServerTick and Shield.ServerTick (`canBeUsedWithShield`).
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
