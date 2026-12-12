use bevy_ecs::prelude::*;

use rsf_server::entity::base_misc_port::{CreatorEntity, creator_entity, set_creator_entity};
use rsf_server::entity::{NetId, Networkable};
use rsf_server::truth::{PrefabInfo, Prefabs};
use rsf_server::vehicle::base_vehicle::owner::{self, OwnerEntry};

const CAR: u32 = 1;
const MODULE: u32 = 2;

fn world() -> World {
    let prefab = |id, chain: &[&str]| PrefabInfo {
        id,
        path: format!("{id}.prefab"),
        type_name: chain[0].into(),
        chain: chain.iter().map(|s| (*s).to_owned()).collect(),
        ..Default::default()
    };
    let mut world = World::new();
    world.insert_resource(Prefabs::new([
        prefab(CAR, &["ModularCar", "BaseModularVehicle", "GroundVehicle", "BaseVehicle", "BaseMountable", "BaseCombatEntity", "BaseEntity"]),
        prefab(MODULE, &["BaseVehicleModule", "BaseCombatEntity", "BaseEntity"]),
    ]));
    world
}

fn spawn(world: &mut World, prefab_id: u32) -> Entity {
    world.spawn(Networkable { id: NetId(u64::from(prefab_id)), prefab_id, group: None, creation_frame: 0 }).id()
}

/// A vehicle's `SetCreatorEntity` lands where its owner code reads `creatorEntity`, keeping its safe area.
#[test]
fn set_creator_entity_on_a_vehicle_is_its_owner_entrys() {
    let mut world = world();
    let (car, player) = (spawn(&mut world, CAR), world.spawn_empty().id());
    world.entity_mut(car).insert(OwnerEntry { safe_radius: 25.0, ..OwnerEntry::default() });
    set_creator_entity(&mut world, car, Some(player));
    assert_eq!(owner::creator(&world, car), Some(player));
    assert_eq!(creator_entity(&world, car), Some(player));
    assert_eq!(world.get::<OwnerEntry>(car).map(|o| o.safe_radius), Some(25.0));
    assert!(world.get::<CreatorEntity>(car).is_none());
    set_creator_entity(&mut world, car, None);
    assert_eq!(creator_entity(&world, car), None);
}

/// Anything else keeps it in `CreatorEntity`, with no owner entry.
#[test]
fn set_creator_entity_off_a_vehicle_is_the_component() {
    let mut world = world();
    let (module, player) = (spawn(&mut world, MODULE), world.spawn_empty().id());
    set_creator_entity(&mut world, module, Some(player));
    assert_eq!(creator_entity(&world, module), Some(player));
    assert!(world.get::<OwnerEntry>(module).is_none());
}
