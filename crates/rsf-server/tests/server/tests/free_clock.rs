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

fn with_individual(h: &mut Harness, type_name: &str, loaded: bool) {
    let w = h.sim.world_mut();
    let Some(prefab) = w.resource::<crate::truth::Prefabs>().id_of("assets/prefabs/weapons/rock/rock.entity.prefab") else { panic!("synthetic truth has the rock") };
    let one = crate::spawn_group::tick::Individual {
        type_name: type_name.into(),
        place: "test".into(),
        prefab,
        position: crate::math::Vec3::new(10.0, 5.0, 10.0),
        rotation: crate::spawn::quat::Quat::IDENTITY,
        one_time: true,
        respawn: (60.0, 120.0),
        spawned: None,
        next_spawn_time: -1.0,
        bounds_mask: None,
        handler_index: None,
    };
    w.insert_resource(crate::spawn_group::SpawnGroups { individuals: vec![one], ..Default::default() });
    w.resource_mut::<crate::persist::Persist>().loaded = loaded;
    install_free(w);
}

#[test]
fn a_fresh_world_runs_the_initial_spawn_and_a_loaded_one_does_not() {
    let spawned = |type_name, loaded| {
        let mut h = Harness::new();
        with_individual(&mut h, type_name, loaded);
        h.sim.world().resource::<crate::spawn_group::SpawnGroups>().individuals[0].spawned
    };
    let fresh = spawned("IndividualSpawner", false);
    assert!(fresh.is_some(), "a fresh world's one-time spawner spawns at InitialSpawn");
    assert!(spawned("IndividualSpawner", true).is_none(), "a loaded world skips InitialSpawn");
    assert!(spawned("IndividualSpawnerNexusOnly", false).is_none(), "no nexus: its spawner stays inactive");
}

fn map_entities_after_boot(loaded: bool) -> usize {
    let mut h = Harness::new();
    let w = h.sim.world_mut();
    let Some(prefab) = w.resource::<crate::truth::Prefabs>().id_of("assets/prefabs/weapons/rock/rock.entity.prefab") else { panic!("synthetic truth has the rock") };
    let (seed, size) = { let i = w.resource::<crate::world::WorldInfo>(); (i.seed, i.size) };
    let dir = std::env::temp_dir().join(format!("rsf-mapspawn-{}-{loaded}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let rec = |x: f32| serde_json::json!({"key": format!("rock@{x}"), "prefabID": prefab, "pos": [x, 5.0, 10.0], "rot": [0.0, 0.0, 0.0, 1.0]});
    let dump = serde_json::json!({"seed": seed, "size": size, "entities": [rec(12.0), rec(10.0)]});
    std::fs::write(dir.join(format!("mapspawn.{size}.{seed}.json")), dump.to_string()).unwrap();
    w.resource_mut::<crate::config::ServerConfig>().truth = dir.clone();
    w.resource_mut::<crate::persist::Persist>().loaded = loaded;
    // CreateImportantEntities also spawns on a fresh world: count the map's prefab only
    let rocks = |w: &mut bevy_ecs::world::World| w.query::<&crate::entity::Networkable>().iter(w).filter(|n| n.prefab_id == prefab).count();
    let before = rocks(w);
    install_free(w);
    let after = rocks(w);
    let _ = std::fs::remove_dir_all(&dir);
    after - before
}

#[test]
fn a_fresh_world_spawns_its_map_entities_and_a_loaded_one_does_not() {
    assert_eq!(map_entities_after_boot(false), 2);
    assert_eq!(map_entities_after_boot(true), 0);
}

#[test]
fn a_recorded_window_keeps_its_pins_in_charge() {
    let mut h = Harness::new();
    h.sim.world_mut().resource_mut::<SpawnPins>().live_save = true;
    install_free(h.sim.world_mut());
    assert!(!h.sim.world().contains_resource::<InvokeHandler>());
}

#[test]
fn a_deadline_the_last_step_left_due_waits_for_the_next_frame() {
    let mut h = Harness::new();
    h.advance(std::time::Duration::from_millis(1));
    let now = h.sim.world().resource::<crate::sim::SimTime>().now;
    let frame = now + crate::sim::frame_period(h.sim.world());
    let at = |h: &mut Harness, t: f32| {
        h.sim.world_mut().insert_resource(crate::weapons::NextDue(Some(t)));
        h.sim.next_deadline()
    };
    assert_eq!(at(&mut h, 0.0), frame, "an overdue source must not re-step at now");
    let soon = now + std::time::Duration::from_micros(500);
    assert!(at(&mut h, soon.as_secs_f32()) < frame, "a future source still splits the frame");
}
