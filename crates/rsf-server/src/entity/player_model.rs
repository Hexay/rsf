//! BasePlayer's model state (a tick's, its finalize, `OnModelState`), and the unwired per-tick misc
//! (pings, held entity, weapon-drawn timer).

use bevy_ecs::prelude::*;
use rsf_antihack::env::model_flags;
use rsf_proto::Message;
use rsf_proto::generated::global::ModelState;
use rsf_proto::generated::unityengine::Vector3;

use super::player::{Player, life};
use crate::math::{Vec3, unity};
use crate::truth::StringPool;

/// What BasePlayer keeps beside `modelState`.
#[derive(Debug, Clone, Default)]
pub struct ModelSync {
    /// `modelStateTick`: the last tick's, until a finalize makes it `modelState`.
    pub tick: Option<ModelState>,
    /// `lastModelState`: what `SendModelState` compares against; `None` until the first send.
    pub last_sent: Option<ModelState>,
}

/// port: ModelState.Equal
#[crate::probe::hit]
pub fn equal(a: &ModelState, b: &ModelState) -> bool {
    let eq = |a: &Vector3, b: &Vector3| unity::eq_v(Vec3::from_proto(a).into(), Vec3::from_proto(b).into());
    let far = |a: f32, b: f32| (a - b).abs() > 0.001;
    a.flags == b.flags
        && !far(a.water_level, b.water_level)
        && eq(&a.look_dir, &b.look_dir)
        && a.pose_type == b.pose_type
        && a.guide_prefab == b.guide_prefab
        && eq(&a.guide_position, &b.guide_position)
        && eq(&a.guide_rotation, &b.guide_rotation)
        && a.guide_valid == b.guide_valid
        && !far(a.ducking, b.ducking)
}

/// port: BasePlayer.CheckModelState — the last tick's model state becomes `modelState`.
/// TODO(exact): no `TriggerForce` is modelled, so `inheritedVelocity` always goes.
#[crate::probe::hit]
pub fn check_model_state(world: &mut World, player: Entity, keep_ducked: bool) {
    let mounted = world.get::<crate::vehicle::Mounted>(player).is_some();
    let Some(mut p) = world.get_mut::<Player>(player) else { return };
    let Some(mut ms) = p.model.tick.take() else { return };
    ms.inherited_velocity = Vector3::default();
    if keep_ducked {
        ms.flags = ms.flags & !model_flags::DUCKED | p.model_state.flags & model_flags::DUCKED;
    }
    super::save_player::update_model_state(&mut ms, p.flags, p.lifestate == life::DEAD);
    if p.lifestate != life::DEAD && !p.has(super::player::flags::SPECTATING) {
        ms.flags = ms.flags & !model_flags::MOUNTED | if mounted { model_flags::MOUNTED } else { 0 };
    }
    p.model_state = ms;
}

/// port: BasePlayer.GetModelWaterLevel
#[crate::probe::hit]
pub fn get_model_water_level(water_factor: f32, is_swimming: bool) -> f32 {
    if is_swimming { crate::math::mathf::max(water_factor, 0.7) } else { water_factor }
}

/// ServerFinalizePlayers' `modelState.waterLevel` from the cached water state.
/// TODO(exact): the deep sea's factor is unknown; the sea at rest stands in.
pub fn set_water_level(world: &mut World, player: Entity) {
    let Some(c) = world.get::<super::antihack::AntiHack>(player).map(|a| a.cached) else { return };
    let factor = c.water_factor.unwrap_or_else(|| crate::metabolism::environment::water_factor(world, player));
    if let Some(mut p) = world.get_mut::<Player>(player) {
        p.model_state.water_level = get_model_water_level(factor, c.swimming);
    }
}

/// port: BasePlayer.HasModelStateChanged
#[crate::probe::hit]
pub fn has_model_state_changed(world: &World, player: Entity) -> bool {
    world.get::<Player>(player).is_none_or(|p| p.model.last_sent.as_ref().is_none_or(|last| !equal(last, &p.model_state)))
}

/// port: BasePlayer.SendModelState — `OnModelState(modelState)` to the network group on a change (or forced).
#[crate::probe::hit]
pub fn send_model_state(world: &mut World, player: Entity, force: bool) {
    if !(force || has_model_state_changed(world, player)) {
        return;
    }
    let Some(mut p) = world.get_mut::<Player>(player) else { return };
    let ms = p.model_state.clone();
    p.model.last_sent = Some(ms.clone());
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
