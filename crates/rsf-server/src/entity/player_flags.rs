//! `BasePlayer.PlayerFlags` and the predicates over them and the mount (breadth pass, unwired).

use bevy_ecs::prelude::*;

use super::player::Player;
use super::saved::Restored;

/// `BasePlayer.PlayerFlags` (BasePlayer.cs:163-196).
pub mod pf {
    pub const COMBAT_ZONE: i32 = 0x2;
    pub const IS_ADMIN: i32 = 0x4;
    pub const RECEIVING_SNAPSHOT: i32 = 0x8;
    pub const SLEEPING: i32 = 0x10;
    pub const SPECTATING: i32 = 0x20;
    pub const WOUNDED: i32 = 0x40;
    pub const IS_DEVELOPER: i32 = 0x80;
    pub const CONNECTED: i32 = 0x100;
    pub const THIRD_PERSON_VIEWMODE: i32 = 0x400;
    pub const EYES_VIEWMODE: i32 = 0x800;
    pub const CHAT_MUTE: i32 = 0x1000;
    pub const NO_SPRINT: i32 = 0x2000;
    pub const AIMING: i32 = 0x4000;
    pub const DISPLAY_SASH: i32 = 0x8000;
    pub const RELAXED: i32 = 0x10000;
    pub const SAFE_ZONE: i32 = 0x20000;
    pub const SERVER_FALL: i32 = 0x40000;
    pub const INCAPACITATED: i32 = 0x80000;
    pub const WORKBENCH1: i32 = 0x100000;
    pub const WORKBENCH2: i32 = 0x200000;
    pub const WORKBENCH3: i32 = 0x400000;
    pub const VOICE_RANGE_BOOST: i32 = 0x800000;
    pub const MODIFY_CLAN: i32 = 0x1000000;
    pub const LOADING_AFTER_TRANSFER: i32 = 0x2000000;
    pub const NO_RESPAWN_ZONE: i32 = 0x4000000;
    pub const IS_IN_TUTORIAL: i32 = 0x8000000;
    pub const IS_RESTRAINED: i32 = 0x10000000;
    pub const CREATIVE_MODE: i32 = 0x20000000;
    pub const WAITING_FOR_GESTURE_INTERACTION: i32 = 0x40000000;
    pub const RAGDOLLING: i32 = i32::MIN;
}

/// port: BasePlayer.HasPlayerFlag(PlayerFlags,PlayerFlags) — every bit of `f`.
#[crate::probe::hit]
pub fn has_flags(flags: i32, f: i32) -> bool {
    flags & f == f
}

/// `playerFlags`: a `Player`'s, else a player-type NPC's from its record; None for anything else.
pub fn get(world: &World, player: Entity) -> Option<i32> {
    world.get::<Player>(player).map(|p| p.flags).or_else(|| Some(world.get::<Restored>(player)?.0.base_player.as_deref()?.player_flags))
}

/// Writes what [`get`] reads; false when it reads nothing.
pub fn put(world: &mut World, player: Entity, flags: i32) -> bool {
    if let Some(mut p) = world.get_mut::<Player>(player) {
        p.flags = flags;
        return true;
    }
    let npc = world.get_mut::<Restored>(player).and_then(|r| Some(&mut r.into_inner().0.base_player.as_deref_mut()?.player_flags));
    npc.map(|f| *f = flags).is_some()
}

/// port: BasePlayer.HasPlayerFlag(PlayerFlags) — gotcha: the static overload is
/// `[AggressiveInlining]`, so vanilla records no nested call: don't go through `has_flags`.
#[crate::probe::hit]
pub fn has_player_flag(world: &World, player: Entity, f: i32) -> bool {
    get(world, player).is_some_and(|flags| flags & f == f)
}

/// port: BasePlayer.IsSleeping
#[crate::probe::hit]
pub fn is_sleeping(world: &World, player: Entity) -> bool {
    has_player_flag(world, player, pf::SLEEPING)
}

/// port: BasePlayer.IsSpectating
#[crate::probe::hit]
pub fn is_spectating(world: &World, player: Entity) -> bool {
    has_player_flag(world, player, pf::SPECTATING)
}

/// port: BasePlayer.IsRelaxed
#[crate::probe::hit]
pub fn is_relaxed(world: &World, player: Entity) -> bool {
    has_player_flag(world, player, pf::RELAXED)
}

/// port: BasePlayer.IsServerFalling
#[crate::probe::hit]
pub fn is_server_falling(world: &World, player: Entity) -> bool {
    has_player_flag(world, player, pf::SERVER_FALL)
}

/// port: BasePlayer.IsLoadingAfterTransfer
#[crate::probe::hit]
pub fn is_loading_after_transfer(world: &World, player: Entity) -> bool {
    has_player_flag(world, player, pf::LOADING_AFTER_TRANSFER)
}

/// port: BasePlayer.IsRagdolling
#[crate::probe::hit]
pub fn is_ragdolling(world: &World, player: Entity) -> bool {
    has_player_flag(world, player, pf::RAGDOLLING)
}

/// port: BasePlayer.IsIncapacitated
#[crate::probe::hit]
pub fn is_incapacitated(world: &World, player: Entity) -> bool {
    has_player_flag(world, player, pf::INCAPACITATED)
}

/// port: BasePlayer.get_IsReceivingSnapshot
#[crate::probe::hit]
pub fn is_receiving_snapshot(world: &World, player: Entity) -> bool {
    has_player_flag(world, player, pf::RECEIVING_SNAPSHOT)
}

/// port: BasePlayer.get_IsAdmin
#[crate::probe::hit]
pub fn is_admin(world: &World, player: Entity) -> bool {
    has_player_flag(world, player, pf::IS_ADMIN)
}

/// port: BasePlayer.get_IsDeveloper
#[crate::probe::hit]
pub fn is_developer(world: &World, player: Entity) -> bool {
    has_player_flag(world, player, pf::IS_DEVELOPER)
}

/// port: BasePlayer.get_IsInTutorial
#[crate::probe::hit]
pub fn is_in_tutorial(world: &World, player: Entity) -> bool {
    has_player_flag(world, player, pf::IS_IN_TUTORIAL)
}

/// port: BasePlayer.get_IsRestrained — alive and restrained.
#[crate::probe::hit]
pub fn is_restrained(world: &World, player: Entity) -> bool {
    !crate::combat::state::is_dead(world, player) && has_player_flag(world, player, pf::IS_RESTRAINED)
}

/// port: BasePlayer.get_IsBot —`userID < 10000000`.
#[crate::probe::hit]
pub fn is_bot(world: &World, player: Entity) -> bool {
    world.get::<Player>(player).is_some_and(|p| p.userid < 10_000_000)
}

/// port: BasePlayer.get_isMounted
#[crate::probe::hit]
pub fn is_mounted(world: &World, player: Entity) -> bool {
    get_mounted(world, player).is_some()
}

/// port: BasePlayer.GetMounted — the seat, while it exists.
#[crate::probe::hit]
pub fn get_mounted(world: &World, player: Entity) -> Option<Entity> {
    world.get::<crate::vehicle::Mounted>(player).map(|m| m.seat).filter(|s| world.get_entity(*s).is_ok())
}

/// port: BasePlayer.GetMountedVehicle — the seat's `VehicleParent`.
#[crate::probe::hit]
pub fn get_mounted_vehicle(world: &World, player: Entity) -> Option<Entity> {
    crate::vehicle::base_vehicle::vehicle_parent(world, get_mounted(world, player)?)
}

/// port: BasePlayer.ShouldInheritNetworkGroup
#[crate::probe::hit]
pub fn should_inherit_network_group() -> bool {
    false
}

/// port: BasePlayer.InSafeZone — the server side is BaseEntity's.
#[crate::probe::hit]
pub fn in_safe_zone(world: &World, player: Entity) -> bool {
    crate::world::safe_zone_trigger::in_safe_zone(world, player)
}

/// port: BasePlayer.TriggeredNoclip — the last violation was NoClip, under `seconds` ago.
#[crate::probe::hit]
pub fn triggered_noclip(world: &World, player: Entity, seconds: f32) -> bool {
    let Some(a) = world.get::<super::antihack::AntiHack>(player) else { return false };
    let p = &a.state.player;
    if p.last_violation_type == rsf_antihack::AntiHackType::NoClip {
        return super::antihack::clock(world) - p.last_violation_time < seconds;
    }
    false
}
