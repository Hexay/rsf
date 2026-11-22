//! BasePlayer's held entity, shield, health cap and inherited velocities (breadth pass, unwired).

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;

use super::inventory::PlayerInventory;
use super::{NetId, NetIndex};
use crate::net::ConnId;

/// `Modifier.ModifierType.Max_Health`.
const MAX_HEALTH: i32 = 4;

/// port: BasePlayer.GetHeldEntity — the active item's held entity, when it is a HeldEntity.
#[crate::probe::hit]
pub fn get_held_entity(world: &World, player: Entity) -> Option<Entity> {
    let item = world.get::<PlayerInventory>(player)?.active()?;
    // TODO(exact): needs Item.GetHeldEntity (the held net id resolved here).
    let e = world.resource::<NetIndex>().0.get(&NetId(item.held_entity)).copied()?;
    super::held::is_held_entity(world, e).then_some(e)
}

/// port: BasePlayer.GetActiveShield
#[crate::probe::hit]
pub fn get_active_shield(world: &World, player: Entity) -> Option<Entity> {
    get_held_entity(world, player)?;
    // TODO(exact): needs HeldEntity.canBeUsedWithShield and ItemModShield (truth has neither); no shields.
    None
}

/// port: BasePlayer.TryGetActiveShield
#[crate::probe::hit]
pub fn try_get_active_shield(world: &World, player: Entity) -> Option<Entity> {
    get_active_shield(world, player)
}

/// `maxHealthOverride` (0 = none) and `_maxHealth` (the prefab's, 100 for a player).
#[derive(Component, Debug, Clone, Copy)]
pub struct MaxHealthFields {
    pub max_health_override: f32,
    pub max_health: f32,
}

impl Default for MaxHealthFields {
    fn default() -> Self {
        Self { max_health_override: 0.0, max_health: crate::combat::state::PLAYER_MAX_HEALTH }
    }
}

/// port: BasePlayer.MaxHealth
#[crate::probe::hit]
pub fn max_health(world: &World, player: Entity) -> f32 {
    let f = world.get::<MaxHealthFields>(player).copied().unwrap_or_default();
    if f.max_health_override > 0.0 {
        return f.max_health_override;
    }
    let m = crate::modifiers::get(world, player).map_or(0.0, |m| m.get_value(MAX_HEALTH, 0.0));
    f.max_health * (1.0 + m)
}

/// port: BasePlayer.TriggerPoint
#[crate::probe::hit]
pub fn trigger_point(world: &World, player: Entity) -> PVec3 {
    super::bounds::position(world, player).unwrap_or_default() + rsf_antihack::noclip::noclip_offset()
}

/// port: BasePlayer.GetMountVelocity
#[crate::probe::hit]
pub fn get_mount_velocity(world: &World, player: Entity) -> PVec3 {
    // TODO(exact): mounted, needs BaseMountable.GetWorldVelocity; zero either way here.
    let _ = super::player_flags::get_mounted(world, player);
    PVec3::ZERO
}

/// port: BasePlayer.GetInheritedProjectileVelocity
#[crate::probe::hit]
pub fn get_inherited_projectile_velocity(world: &World, player: Entity, direction: PVec3) -> PVec3 {
    // TODO(exact): mounted, needs BaseMountable.GetInheritedProjectileVelocity; BaseEntity's either way.
    crate::deployable::sam::velocity::inherited_projectile_velocity(world, player, direction)
}

/// port: BasePlayer.GetInheritedDropVelocity
#[crate::probe::hit]
pub fn get_inherited_drop_velocity(world: &World, player: Entity) -> PVec3 {
    // TODO(exact): needs BaseEntity.GetInheritedDropVelocity / BaseMountable.GetInheritedDropVelocity.
    let _ = super::player_flags::get_mounted(world, player);
    PVec3::ZERO
}

/// port: BasePlayer.get_Connection — `net.connection`.
#[crate::probe::hit]
pub fn connection(world: &World, player: Entity) -> Option<ConnId> {
    world.get::<super::player::Player>(player)?.owner
}

/// port: BasePlayer.CopyRotation — `viewAngles` from `other`, then SendNetworkUpdate_Position.
#[crate::probe::hit]
pub fn copy_rotation(world: &mut World, player: Entity, other: Entity) {
    let Some(v) = world.get::<super::player::Player>(other).map(|p| p.view_angles) else { return };
    if let Some(mut p) = world.get_mut::<super::player::Player>(player) {
        p.view_angles = v;
    }
    super::network::send_network_update_position(world, player);
}
