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

/// `HeldEntity.canBeUsedWithShield`.
pub fn can_be_used_with_shield(world: &World, held: Entity) -> bool {
    world
        .get::<super::Networkable>(held)
        .and_then(|n| world.resource::<crate::truth::Prefabs>().get(n.prefab_id))
        .is_some_and(|p| p.can_be_used_with_shield)
}

/// port: BasePlayer.GetActiveShield — the worn shield, with something held that takes one.
#[crate::probe::hit]
pub fn get_active_shield(world: &World, player: Entity) -> Option<Entity> {
    get_held_entity(world, player)?;
    if !can_be_used_with_shield(world, get_held_entity(world, player)?) {
        return None;
    }
    let item = crate::item::take::any_backpack(&world.get::<PlayerInventory>(player)?.containers)?;
    if !world.resource::<crate::truth::ItemDefinitions>().get(item.itemid)?.shield {
        return None;
    }
    let e = world.resource::<NetIndex>().0.get(&NetId(item.held_entity)).copied()?;
    super::held_port::is_shield(world, e).then_some(e)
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
/// inlines: BasePlayer.NoClipOffset
#[crate::probe::hit]
pub fn trigger_point(world: &World, player: Entity) -> PVec3 {
    super::bounds::position(world, player).unwrap_or_default() + rsf_antihack::noclip::noclip_offset()
}

/// port: BasePlayer.GetMountVelocity
#[crate::probe::hit]
pub fn get_mount_velocity(world: &World, player: Entity) -> PVec3 {
    super::player_flags::get_mounted(world, player).map_or(PVec3::ZERO, |m| crate::deployable::sam::velocity::world_velocity(world, m))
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
    let from = super::player_flags::get_mounted(world, player).unwrap_or(player);
    super::hierarchy_port::inherited_drop_velocity(world, from)
}

/// port: BasePlayer.get_Connection — `net.connection`.
#[crate::probe::hit]
pub fn connection(world: &World, player: Entity) -> Option<ConnId> {
    world.get::<super::player::Player>(player)?.owner
}

/// port: BasePlayer.CopyRotation — `viewAngles` from `other`, then SendNetworkUpdate_Position.
#[crate::probe::hit]
pub fn copy_rotation(world: &mut World, player: Entity, other: Entity) {
    let Some(v) = super::player_pins::view_angles(world, other) else { return };
    super::player_pins::override_view_angles(world, player, v);
    super::network::send_network_update_position(world, player);
}
