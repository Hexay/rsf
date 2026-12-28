//! `MaxHealth()` and its virtual overrides (26139947): every caller reads it through `max_health`.
//! Tests: tests/server/unit/combat_max_health.rs.

use bevy_ecs::prelude::*;

use crate::deployable::ctx::is;
use crate::entity::Networkable;
use crate::entity::player::Player;
use crate::entity::saved::Restored;

/// `BaseCombatEntity._maxHealth` / `maxHealthOverride` once code set them (`InitializeHealth`,
/// `SetMaxHealth`, `OverrideMaxHealth`, `ResetState`); absent = as loaded (`max_health_override`)
/// with the prefab's `_maxHealth`.
#[derive(Component, Debug, Clone, Copy, Default, PartialEq)]
pub struct MaxHealthState {
    pub max: Option<f32>,
    pub max_override: f32,
}

/// `maxHealthOverride` (0: none): as code set it, else as `BaseCombatEntity.Load` restored it.
pub fn max_health_override(world: &World, e: Entity) -> f32 {
    if let Some(s) = world.get::<MaxHealthState>(e) {
        return s.max_override;
    }
    world.get::<Restored>(e).and_then(|r| r.0.base_combat.as_deref()).map_or(0.0, |c| c.max_health_override)
}

/// `_maxHealth`: as code set it, else the prefab's `startHealth` (`InitializeHealth(StartHealth(), StartMaxHealth())`).
pub fn base_max_health(world: &World, e: Entity) -> f32 {
    world.get::<MaxHealthState>(e).and_then(|s| s.max).unwrap_or_else(|| prefab_start_health(world, e))
}

fn prefab_start_health(world: &World, e: Entity) -> f32 {
    world
        .get::<Networkable>(e)
        .and_then(|n| world.resource::<crate::truth::Prefabs>().get(n.prefab_id))
        .and_then(|p| p.start_health)
        .unwrap_or(0.0)
}

/// port: BaseCombatEntity.MaxHealth — the override when positive, else `_maxHealth`; dispatched to
/// the overrides of BasePlayer, BuildingBlock, ResourceEntity, HotAirBalloonEquipment (the parent
/// balloon's), BaseVehicleModule/ModularCar (the item's `condition.max`) and HumanNPC/ScarecrowNPC
/// (`startHealth`). HotAirBalloon's server side and BasePet's are the base one.
#[crate::probe::hit]
pub fn max_health(world: &World, e: Entity) -> f32 {
    if world.get::<Player>(e).is_some() {
        return crate::entity::player_held::max_health(world, e);
    }
    if world.get::<crate::building::block::Block>(e).is_some() {
        if let Some(max) = crate::building::block_port::boat_max_health(world, e) {
            return max;
        }
        return crate::building::block_port::max_health(world, e);
    }
    let prefab = world.get::<Networkable>(e).map_or(0, |n| n.prefab_id);
    let Some(info) = world.resource::<crate::truth::Prefabs>().get(prefab) else {
        return base_max_health(world, e);
    };
    if info.is("ResourceEntity") {
        return info.start_health.unwrap_or(0.0);
    }
    if info.is("HotAirBalloonEquipment")
        && let Some(hab) = crate::entity::networkable_port::get_parent_entity(world, e).filter(|&p| is(world, p, "HotAirBalloon"))
    {
        return max_health(world, hab);
    }
    let over = max_health_override(world, e);
    if over > 0.0 {
        return over;
    }
    if let Some(m) = super::hurt::vehicle_module_max_health(world, prefab) {
        return m;
    }
    if info.is("HumanNPC") || info.is("ScarecrowNPC") {
        return info.start_health.unwrap_or(0.0);
    }
    if info.is("HotAirBalloon")
        && let Some(m) = crate::vehicle::balloon_equip::max_health(world, e)
    {
        return m;
    }
    base_max_health(world, e)
}
