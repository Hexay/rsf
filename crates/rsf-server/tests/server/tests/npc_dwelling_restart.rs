//! A saved `NPCDwelling`'s points are in its map zone after a restart (`NPCDwelling.ServerInit` runs while the
//! save loads, over zones the world generation left): det-critters' desert base, whose own zone holds no point.

use std::sync::Arc;

use rsf_physics::{Collider, Geom, PhysicsWorld, v3};
use rsf_proto::generated::protobuf::{PrefabData, VectorData};
use serde_json::{Value, json};

use super::harness::{Harness, SEED, SIZE};
use crate::conn::auth::DevAuth;
use crate::math::Vec3;
use crate::npc::brain::NpcAi;
use crate::physics::Physics;
use crate::sim::Content;
use crate::testing::{synthetic_map, synthetic_truth_files};
use crate::truth::monument_zones::MonumentZones;

const DWELLING: u32 = 4_000_000_101;
const BASE: u32 = 4_000_000_102;
const SHIP: u32 = 4_000_000_103;

/// The base's prefab: a zone without points on its root, as desert_military_base_d's.
fn zones() -> MonumentZones {
    let zero = json!({"x": 0.0, "y": 0.0, "z": 0.0});
    let node = json!({"name": "base", "parent": null, "active": true, "position": zero, "rotation": {"x": 0.0, "y": 0.0, "z": 0.0, "w": 1.0}, "scale": {"x": 1.0, "y": 1.0, "z": 1.0}});
    let zone = json!({"node": 0, "enabled": true, "virtual": false, "terrainYOnEnable": false, "gridCellSize": null, "gridPoints": null,
        "bounds": {"center": zero, "extents": {"x": 70.0, "y": 50.0, "z": 70.0}}, "movePoints": [], "coverPoints": [], "paths": []});
    let text = json!({"failed": [], "prefabs": [{"prefabID": BASE, "nodes": [node], "zones": [zone], "entrances": [], "links": []}]});
    MonumentZones::from_json(&text.to_string()).unwrap()
}

/// A 1 m box at `at` on the World layer.
fn cube(at: [f32; 3]) -> Collider {
    let geom = Geom::Box(rsf_physics::Obb { center: v3(at[0], at[1], at[2]), rotation: rsf_physics::Quat::IDENTITY, half: v3(0.5, 0.5, 0.5) });
    Collider { geom, layer: 16, owner: 0, px: None }
}

/// A wall stands on the dwelling's second point, a trigger on its third.
fn physics() -> Physics {
    let mut world = PhysicsWorld::new(None, vec![cube([3.0, 1.5, 5.0])]);
    world.set_static_triggers(vec![cube([5.0, 1.5, 8.0])]);
    Physics { world: Arc::new(world), ..Physics::empty() }
}

fn content() -> Content {
    let mut files = synthetic_truth_files();
    let mut e: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    e.push(json!({"prefabID": DWELLING, "path": "assets/test/dwelling.prefab", "type": "NPCDwelling", "typeChain": ["NPCDwelling", "BaseEntity"], "fields": {}}));
    e.push(json!({"prefabID": SHIP, "path": "assets/test/ship.prefab", "type": "BaseEntity", "typeChain": ["BaseEntity"], "fields": {}}));
    files[1] = Value::Array(e).to_string();
    let mut truth = crate::truth::parse(&files).unwrap();
    truth.prefabs.monument_zones = Arc::new(zones());
    Content { truth, physics: Some(physics()), ..Default::default() }
}

fn boot(npcs: &std::path::Path, content: Content) -> Harness {
    let mut map = crate::world::map::from_bytes(&synthetic_map(SIZE, -20.0, 30.0), SEED).unwrap();
    let one = VectorData { x: 1.0, y: 1.0, z: 1.0 };
    map.prefabs.push(PrefabData { id: BASE, position: VectorData::default(), rotation: VectorData::default(), scale: one, ..Default::default() });
    let live = |cfg: &mut crate::config::ServerConfig| {
        cfg.ai.npc_live = true;
        cfg.ai.npcs = Some(npcs.into());
        cfg.ai.npc_designs = Some(std::env::temp_dir());
    };
    Harness::on_map(live, content, Box::new(DevAuth::default()), map)
}

#[test]
fn a_saved_dwellings_points_join_the_bases_zone_as_it_loads() {
    let point = |x: f32, z: f32| json!({"active": true, "position": {"x": x, "y": 0.0, "z": z}});
    let npcs = std::env::temp_dir().join(format!("rsf-dwelling-restart-{}.json", std::process::id()));
    let text = json!({"prefabs": [], "dwellings": [{"prefabID": DWELLING, "movePoints": [point(2.0, 0.0), point(-2.0, 0.0), point(0.0, 3.0)], "coverPoints": []}]});
    std::fs::write(&npcs, text.to_string()).unwrap();
    let mut h = boot(&npcs, content());
    let w = h.sim.world_mut();
    let e = crate::entity::spawn::spawn_prefab(w, DWELLING, Vec3::new(5.0, 1.0, 5.0), Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0)).unwrap();
    crate::lifecycle::server_init(w, e);
    let save = crate::world::sav::from_bytes(&crate::persist::write::to_bytes(w).0).unwrap();
    assert!(w.resource::<NpcAi>().data.zones[0].move_points.is_empty(), "the zone's own");
    let h = boot(&npcs, Content { save: Some(save), ..content() });
    std::fs::remove_file(&npcs).unwrap();
    let points: Vec<_> = h.sim.world().resource::<NpcAi>().data.zones[0].move_points.iter().map(|p| p.pos).collect();
    assert_eq!(points, [[7.0, 1.0, 5.0]], "neither the point in the wall nor the one in the trigger");
}

/// A ghost ship's own zone and wake trigger (npcs.json `entityZones`): a scientist aboard with nobody near sleeps.
#[test]
fn a_saved_ships_own_zone_sleeps_its_scientists_after_a_restart() {
    let npcs = std::env::temp_dir().join(format!("rsf-ship-restart-{}.json", std::process::id()));
    let zero = json!({"x": 0.0, "y": 0.0, "z": 0.0});
    let one = json!({"x": 1.0, "y": 1.0, "z": 1.0});
    let zone = json!({"position": zero, "lossyScale": one, "bounds": {"center": zero, "extents": {"x": 20.0, "y": 20.0, "z": 20.0}}, "virtual": false, "shouldSleepAI": true});
    let wake = json!({"position": zero, "size": {"x": 30.0, "y": 30.0, "z": 30.0}, "isBox": false, "zones": [0]});
    let text = json!({"prefabs": [], "dwellings": [], "entityZones": [{"prefabID": SHIP, "zones": [zone], "wakes": [wake]}]});
    std::fs::write(&npcs, text.to_string()).unwrap();
    let asleep = |w: &mut bevy_ecs::world::World| {
        let npc = w.spawn_empty().id();
        crate::npc::entity_zones::register(w, npc, [205.0, 1.0, 200.0])
    };
    let mut h = boot(&npcs, content());
    let w = h.sim.world_mut();
    assert!(!asleep(w), "no ship yet");
    crate::entity::spawn::create_entity(w, SHIP, Vec3::new(200.0, 1.0, 200.0), Vec3::ZERO).unwrap();
    assert!(asleep(w), "a fresh ship's");
    let save = crate::world::sav::from_bytes(&crate::persist::write::to_bytes(w).0).unwrap();
    let mut h = boot(&npcs, Content { save: Some(save), ..content() });
    std::fs::remove_file(&npcs).unwrap();
    assert!(asleep(h.sim.world_mut()), "the loaded ship's");
}
