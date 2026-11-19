use super::harness::{Harness, NET};
use crate::determinism::start::install_free;
use crate::entity::invoke_handler::InvokeHandler;
use crate::gather::pins::SpawnPins;

#[test]
fn a_free_clock_server_gets_the_boot_invokes_and_keeps_stepping() {
    let mut h = Harness::new();
    install_free(h.sim.world_mut());
    assert!(h.sim.world().contains_resource::<InvokeHandler>());
    h.advance(NET * 20);
}

fn with_individual(h: &mut Harness, loaded: bool) {
    let w = h.sim.world_mut();
    let Some(prefab) = w.resource::<crate::truth::Prefabs>().id_of("assets/prefabs/weapons/rock/rock.entity.prefab") else { panic!("synthetic truth has the rock") };
    let one = crate::spawn_group::tick::Individual {
        place: "test".into(),
        prefab,
        position: crate::math::Vec3::new(10.0, 5.0, 10.0),
        rotation: crate::spawn::quat::Quat::IDENTITY,
        one_time: true,
        respawn: (60.0, 120.0),
        spawned: None,
        next_spawn_time: -1.0,
    };
    w.insert_resource(crate::spawn_group::SpawnGroups { individuals: vec![one], ..Default::default() });
    w.resource_mut::<crate::persist::Persist>().loaded = loaded;
    install_free(w);
}

#[test]
fn a_fresh_world_runs_the_initial_spawn_and_a_loaded_one_does_not() {
    let spawned = |loaded| {
        let mut h = Harness::new();
        with_individual(&mut h, loaded);
        h.sim.world().resource::<crate::spawn_group::SpawnGroups>().individuals[0].spawned
    };
    let fresh = spawned(false);
    assert!(fresh.is_some(), "a fresh world's one-time spawner spawns at InitialSpawn");
    assert!(spawned(true).is_none(), "a loaded world skips InitialSpawn");
}

#[test]
fn a_recorded_window_keeps_its_pins_in_charge() {
    let mut h = Harness::new();
    h.sim.world_mut().resource_mut::<SpawnPins>().live_save = true;
    install_free(h.sim.world_mut());
    assert!(!h.sim.world().contains_resource::<InvokeHandler>());
}
