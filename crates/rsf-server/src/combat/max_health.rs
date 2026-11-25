//! `MaxHealth()` and its virtual overrides (26139947): every caller reads it through `max_health`.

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
/// TODO(exact): BoatBuildingBlock's `ContributingHealth` (unported: `_maxHealth`).
#[crate::probe::hit]
pub fn max_health(world: &World, e: Entity) -> f32 {
    if world.get::<Player>(e).is_some() {
        return crate::entity::player_held::max_health(world, e);
    }
    if world.get::<crate::building::block::Block>(e).is_some() {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::combat::health_port;
    use crate::combat::hurt::Combat;
    use crate::entity::NetId;
    use crate::truth::{ItemDefinition, ItemDefinitions, PrefabInfo, Prefabs};

    const MODULE: u32 = 7;
    const CAR: u32 = 8;

    /// Module prefabs carry `startHealth` 0 (26139947: every BaseVehicleModule); the max is the
    /// repair item's `condition.max`, which a fallback to `startHealth` would clamp to 0.
    fn world() -> World {
        let prefab = |id, class: &str, item: &str| {
            let mut p = PrefabInfo {
                id,
                path: format!("{item}.prefab"),
                type_name: class.into(),
                chain: [class, "BaseCombatEntity", "BaseEntity"].iter().map(|s| (*s).to_owned()).collect(),
                start_health: Some(if class == "ModularCar" { 1.0 } else { 0.0 }),
                ..Default::default()
            };
            p.fields.repair.item = Some(item.to_owned());
            p
        };
        let item = |itemid, shortname: &str, max| ItemDefinition {
            itemid,
            shortname: shortname.into(),
            max_condition: Some(max),
            condition_max: max,
            ..Default::default()
        };
        let mut world = World::new();
        world.insert_resource(Prefabs::new([prefab(MODULE, "BaseVehicleModule", "vehicle.1mod.flatbed"), prefab(CAR, "ModularCar", "vehicle.chassis.2mod")]));
        world.insert_resource(ItemDefinitions::new([item(1, "vehicle.1mod.flatbed", 250.0), item(2, "vehicle.chassis.2mod", 200.0)]));
        world.insert_resource(crate::entity::NetIndex::default());
        world
    }

    fn spawn(world: &mut World, prefab_id: u32, health: f32) -> Entity {
        let id = NetId(u64::from(prefab_id));
        let e = world.spawn((Networkable { id, prefab_id, group: None, creation_frame: 0 }, Combat { health, dead: false, last_notify_frame: 0 })).id();
        world.resource_mut::<crate::entity::NetIndex>().0.insert(id, e);
        e
    }

    #[test]
    fn module_and_car_max_is_item_condition_not_start_health() {
        let mut world = world();
        let module = spawn(&mut world, MODULE, 100.0);
        let car = spawn(&mut world, CAR, 100.0);
        assert_eq!(max_health(&world, module), 250.0);
        assert_eq!(max_health(&world, car), 200.0);
        assert_eq!(health_port::health_fraction(&world, module), 0.4);
    }

    #[test]
    fn set_health_clamps_a_module_to_its_item_max() {
        let mut world = world();
        let module = spawn(&mut world, MODULE, 100.0);
        health_port::set_health(&mut world, module, 240.0);
        assert_eq!(crate::combat::state::health(&world, module), 240.0);
        health_port::set_health(&mut world, module, 900.0);
        assert_eq!(crate::combat::state::health(&world, module), 250.0);
    }

    #[test]
    fn clearing_the_override_falls_back_to_the_item_max() {
        let mut world = world();
        let module = spawn(&mut world, MODULE, 100.0);
        health_port::override_max_health(&mut world, module, 50.0, false, true);
        assert_eq!(crate::combat::state::health(&world, module), 50.0);
        health_port::override_max_health(&mut world, module, 0.0, false, true);
        assert_eq!(max_health(&world, module), 250.0);
        assert_eq!(crate::combat::state::health(&world, module), 50.0);
    }
}
