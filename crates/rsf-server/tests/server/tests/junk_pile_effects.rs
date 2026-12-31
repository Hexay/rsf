//! A junk pile's end on a live server's `InvokeHandler` (`spawn_group::junk_sink`): it times out, is
//! looted, or lies on a sleeping bag.

use std::sync::Arc;

use bevy_ecs::prelude::Entity;
use rsf_physics::library::{ColliderLibrary, Part, PartShape};
use serde_json::json;

use super::harness::Harness;
use super::invoke_effects::{BAG, CRATE, LAND_PILE, SCIENTIST_CRATE, WATER_PILE, live, spawn, stay};
use crate::base::flags::{self, RESERVED8};
use crate::entity::Transform;
use crate::entity::invoke_handler::{InvokeHandler, Key};
use crate::math::Vec3;
use crate::physics::Physics;
use crate::spawn_group::{Dwelling, SpawnGroups, anchored, junk, junk_sink};
use crate::truth::StringPool;

const AT: Vec3 = Vec3::new(5.0, 1.0, 5.0);

/// `prefab`'s groups: one filled with a crate and its `NPCSpawn` (non-temporary).
fn dwelling(h: &mut Harness, prefab: u32) {
    let w = h.sim.world_mut();
    let group = |own: u32, temporary: bool| {
        let v = json!({"numToSpawnPerTickMin": 1, "numToSpawnPerTickMax": 1, "maxPopulation": 1, "isSpawnerActive": true, "wantsInitialSpawn": true,
            "shouldFillOnSpawn": true, "respawnDelayMin": "Infinity", "respawnDelayMax": "Infinity", "temporary": temporary,
            "$rotation": {"w": 1.0}, "$points": [{"$type": "GenericSpawnPoint", "$rotation": {"w": 1.0}}]});
        let mut g = anchored::parse(&v, w.resource::<StringPool>());
        g.prefabs = vec![(Some(own), 1)];
        g
    };
    let d = Dwelling { npc_spawn_chance: 1.0, npc_spawner: Some(1), spawn_groups: vec![0], groups: vec![group(CRATE, true), group(SCIENTIST_CRATE, false)] };
    w.get_resource_or_init::<SpawnGroups>().dwellings.insert(prefab, d);
}

/// `prefab` spawned with its [`dwelling`], a second past `Spawn`.
fn pile(h: &mut Harness, prefab: u32) -> Entity {
    dwelling(h, prefab);
    let w = h.sim.world_mut();
    let e = spawn(w, prefab, AT);
    junk::spawn_whole(w, e);
    stay(h, 3);
    e
}

fn crates(h: &Harness, group: usize) -> Vec<Entity> {
    h.sim.world().resource::<SpawnGroups>().live[group].spawned.iter().map(|&(e, _)| e).collect()
}

fn alive(h: &Harness, e: Entity) -> bool {
    h.sim.world().get_entity(e).is_ok()
}

/// `method`'s run moved to the next step.
fn due_now(h: &mut Harness, e: Entity, method: &'static str) {
    let now = crate::determinism::start::time(h.sim.world());
    let mut handler = h.sim.world_mut().resource_mut::<InvokeHandler>();
    let a = handler.listed(Key::named(e, method)).unwrap_or_else(|| panic!("{method} is not scheduled"));
    handler.insert(a, now);
}

#[test]
fn a_pile_times_out_sinks_and_is_gone_with_its_loot() {
    let mut h = live();
    let e = pile(&mut h, LAND_PILE);
    let loot = crates(&h, 0);
    assert_eq!(loot.len(), 1);
    due_now(&mut h, e, junk_sink::TIME_OUT);
    stay(&mut h, 1);
    assert!(flags::has(h.sim.world(), e, RESERVED8), "sinking");
    assert_eq!(h.sim.world().get::<Transform>(e).unwrap().position.y, AT.y - 5.0);
    assert!(!alive(&h, loot[0]), "ClearSpawnGroups");
    stay(&mut h, 20);
    assert!(alive(&h, e));
    stay(&mut h, 3);
    assert!(!alive(&h, e), "KillMe after 22 s");
    assert!(h.sim.world().resource::<SpawnGroups>().live.iter().all(|l| l.owner.is_none()));
}

#[test]
fn a_pile_waits_for_the_players_near_it() {
    let mut h = live();
    let e = pile(&mut h, LAND_PILE);
    h.join(1, 1);
    h.wake(1, AT);
    let player = super::damage_fixture::player(&h, 1);
    h.sim.world_mut().get_mut::<Transform>(player).unwrap().position = AT;
    due_now(&mut h, e, junk_sink::TIME_OUT);
    stay(&mut h, 2);
    assert!(!flags::has(h.sim.world(), e, RESERVED8), "a player is near");
    h.disconnect(1);
    h.sim.world_mut().get_mut::<Transform>(player).unwrap().position = Vec3::new(400.0, 1.0, 400.0);
    stay(&mut h, 27);
    assert!(!flags::has(h.sim.world(), e, RESERVED8), "it asks again after 30 s");
    stay(&mut h, 4);
    assert!(flags::has(h.sim.world(), e, RESERVED8));
}

#[test]
fn a_looted_pile_sinks_after_90_s_empty() {
    let mut h = live();
    let e = pile(&mut h, LAND_PILE);
    stay(&mut h, 60);
    assert!(!flags::has(h.sim.world(), e, RESERVED8), "a full pile stays");
    let loot = crates(&h, 0);
    crate::entity::kill::kill(h.sim.world_mut(), loot[0]);
    // three CheckEmpty runs, 30 ± 5 s apart, the first within one period
    stay(&mut h, 50);
    assert!(!flags::has(h.sim.world(), e, RESERVED8));
    stay(&mut h, 60);
    assert!(!alive(&h, e) || flags::has(h.sim.world(), e, RESERVED8));
}

#[test]
fn a_pile_on_a_sleeping_bag_is_killed() {
    for on_bag in [true, false] {
        let mut h = live();
        let w = h.sim.world_mut();
        let mut lib = ColliderLibrary::default();
        let shape = PartShape::Box { center: rsf_physics::Vec3::ZERO, size: rsf_physics::v3(1.0, 1.0, 1.0) };
        lib.insert_prefab(BAG, vec![Part { layer: rsf_physics::layers::layer::DEPLOYED, exclude_layers: 0, chain: vec![], shape }]);
        w.resource_mut::<Physics>().library = Arc::new(lib);
        if on_bag {
            let bag = spawn(w, BAG, AT);
            crate::entity::colliders::add_colliders(w, bag);
        }
        let e = pile(&mut h, LAND_PILE);
        stay(&mut h, 5);
        assert_eq!(alive(&h, e), !on_bag);
    }
}

/// `entity.spawn` and plugins: no population placed it.
#[test]
fn a_pile_from_the_console_has_its_loot_and_times_out() {
    let mut h = live();
    dwelling(&mut h, LAND_PILE);
    let e = crate::entity::spawn::create_entity(h.sim.world_mut(), LAND_PILE, AT, Vec3::ZERO).unwrap();
    stay(&mut h, 3);
    let live = &h.sim.world().resource::<SpawnGroups>().live;
    assert_eq!(live.iter().map(|l| l.owner).collect::<Vec<_>>(), [Some(e); 2], "its groups, once");
    assert_eq!(crates(&h, 0).len(), 1);
    due_now(&mut h, e, junk_sink::TIME_OUT);
    stay(&mut h, 26);
    assert!(!alive(&h, e));
}

#[test]
fn a_water_pile_times_out_too() {
    let mut h = live();
    let e = pile(&mut h, WATER_PILE);
    due_now(&mut h, e, junk_sink::TIME_OUT);
    stay(&mut h, 26);
    assert!(!alive(&h, e));
}
