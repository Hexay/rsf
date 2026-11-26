use bevy_ecs::prelude::*;

use rsf_server::combat::health_port;
use rsf_server::combat::hurt::Combat;
use rsf_server::combat::max_health::max_health;
use rsf_server::combat::state::health;
use rsf_server::entity::{NetId, NetIndex, Networkable};
use rsf_server::truth::{ItemDefinition, ItemDefinitions, PrefabInfo, Prefabs};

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
    world.insert_resource(NetIndex::default());
    world
}

fn spawn(world: &mut World, prefab_id: u32, hp: f32) -> Entity {
    let id = NetId(u64::from(prefab_id));
    let e = world.spawn((Networkable { id, prefab_id, group: None, creation_frame: 0 }, Combat { health: hp, dead: false, last_notify_frame: 0 })).id();
    world.resource_mut::<NetIndex>().0.insert(id, e);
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
    assert_eq!(health(&world, module), 240.0);
    health_port::set_health(&mut world, module, 900.0);
    assert_eq!(health(&world, module), 250.0);
}

#[test]
fn clearing_the_override_falls_back_to_the_item_max() {
    let mut world = world();
    let module = spawn(&mut world, MODULE, 100.0);
    health_port::override_max_health(&mut world, module, 50.0, false, true);
    assert_eq!(health(&world, module), 50.0);
    health_port::override_max_health(&mut world, module, 0.0, false, true);
    assert_eq!(max_health(&world, module), 250.0);
    assert_eq!(health(&world, module), 50.0);
}
