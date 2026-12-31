//! A floating junk pile or a dive site that its own `Spawn` kills: beside a large vehicle, in a monument, in a boat
//! station's build area. Each is spawned by an admin's `entity.spawn`.

use std::sync::Arc;

use bevy_ecs::prelude::Entity;
use rsf_physics::library::{ColliderLibrary, Part, PartShape};
use serde_json::json;

use super::harness::{Harness, SIZE, packets};
use super::invoke_effects::{BAG, LAND_PILE, WATER_PILE, live, spawn, stay};
use super::sharks::content_of;
use crate::entity::invoke_handler::InvokeHandler;
use crate::entity::{Networkable, Transform};
use crate::math::Vec3;
use crate::net::ConnId;
use crate::physics::Physics;
use crate::spawn_group::SpawnGroups;
use crate::world::layers::{BIOME_PLANES, BiomeMap, SPLAT_PLANES, SplatMap, TerrainLayers, TopologyMap};

const OCEAN: i32 = 128;
const MONUMENT: i32 = 0x400;
const SITE: u32 = 0x7500_0101;
const STATION: u32 = 0x7500_0102;

fn with_topology(mut h: Harness, topology: i32) -> Harness {
    h.sim.world_mut().insert_resource(TerrainLayers {
        size: SIZE as f32,
        topology: TopologyMap::new(2, vec![topology; 4]).unwrap(),
        biome: BiomeMap::new(2, vec![0; 4 * BIOME_PLANES]).unwrap(),
        splat: SplatMap::new(2, vec![0; 4 * SPLAT_PLANES]).unwrap(),
        water: None,
    });
    h.join(1, 100);
    crate::conn::connection_mut(h.sim.world_mut(), ConnId(1)).unwrap().auth_level = 2;
    h
}

/// `prefab` with a 1 m box on the `Vehicle_Large` layer, at `at`.
fn large_vehicle(h: &mut Harness, prefab: u32, at: Vec3) {
    let w = h.sim.world_mut();
    let mut lib = ColliderLibrary::default();
    let shape = PartShape::Box { center: rsf_physics::Vec3::ZERO, size: rsf_physics::v3(1.0, 1.0, 1.0) };
    lib.insert_prefab(prefab, vec![Part { layer: rsf_physics::layers::layer::VEHICLE_LARGE, exclude_layers: 0, chain: vec![], shape }]);
    w.resource_mut::<Physics>().library = Arc::new(lib);
    let e = spawn(w, prefab, at);
    crate::entity::colliders::add_colliders(w, e);
}

/// An admin's `entity.spawn` of `prefab` (file name `name`), its pile if it is still there and the reply.
fn spawned(h: &mut Harness, prefab: u32, name: &str) -> (Option<Entity>, String) {
    let out = super::death_marker::console(h, 1, &format!("entity.spawn {name} 5,5,5"));
    let w = h.sim.world_mut();
    let e = w.query::<(Entity, &Networkable)>().iter(w).find(|(_, n)| n.prefab_id == prefab).map(|(e, _)| e);
    (e, format!("{:?}", packets(&out, 1)))
}

#[test]
fn a_floating_pile_in_a_monument_is_gone_at_once() {
    for (prefab, topology, stays) in [(WATER_PILE, OCEAN, true), (WATER_PILE, MONUMENT, false), (LAND_PILE, MONUMENT, true)] {
        let mut h = with_topology(live(), topology);
        let (e, reply) = spawned(&mut h, prefab, &format!("{prefab:x}"));
        assert_eq!(e.is_some(), stays, "{prefab:x} on topology {topology}");
        let named = if stays { format!("spawned {prefab:x}[") } else { format!("spawned {prefab:x} at") };
        assert!(reply.contains(&named), "{reply}");
        if prefab == WATER_PILE && stays {
            assert_eq!(h.sim.world().get::<Transform>(e.unwrap()).unwrap().position.y, 0.0, "it floats");
        }
    }
}

#[test]
fn a_floating_pile_beside_a_large_vehicle_is_gone_at_once() {
    for (off, stays) in [(4.0, false), (9.0, true)] {
        let mut h = with_topology(live(), OCEAN);
        large_vehicle(&mut h, BAG, Vec3::new(5.0 + off, 0.0, 5.0));
        assert_eq!(spawned(&mut h, WATER_PILE, &format!("{WATER_PILE:x}")).0.is_some(), stays, "{off} m off");
        stay(&mut h, 3);
        let owners = h.sim.world().get_resource::<SpawnGroups>().map_or(0, |s| s.live.iter().filter(|l| l.owner.is_some() || !l.spawned.is_empty()).count());
        assert!(stays || owners == 0, "no loot of a pile that isn't there");
    }
}

#[test]
fn a_dive_site_in_a_boat_stations_area_is_gone_at_once() {
    let entity = |id: u32, chain: [&str; 3]| json!({"prefabID": id, "path": format!("assets/test/{id:x}.prefab"), "type": chain[0], "typeChain": chain, "fields": {"startHealth": 100.0}, "flags": 0});
    let component = json!({"prefabID": SITE, "$rootScale": {"x": 1.0, "y": 1.0, "z": 1.0},
        "bounds": {"center": {"x": 0.0, "y": 0.0, "z": 0.0}, "extents": {"x": 2.0, "y": 2.0, "z": 2.0}}, "networkRange": "Medium", "components": []});
    // the area is 18 x 10.5 x 33 m, its middle 18 m behind the station; the grid query misses a station in the next 32 m cell
    for (station, stays) in [(Vec3::new(5.0, 0.0, 15.0), false), (Vec3::new(5.0, 0.0, 23.0), true), (Vec3::new(5.0, 0.0, -14.0), true)] {
        let c = content_of(vec![entity(SITE, ["DiveSite", "JunkPile", "BaseEntity"]), entity(STATION, ["BoatBuildingStation", "DecayEntity", "BaseEntity"])], component.clone());
        let mut h = Harness::with_content(|_| {}, c);
        h.sim.world_mut().insert_resource(InvokeHandler::default());
        let mut h = with_topology(h, OCEAN);
        spawn(h.sim.world_mut(), STATION, station);
        assert_eq!(spawned(&mut h, SITE, &format!("{SITE:x}")).0.is_some(), stays, "station at {}", station.z);
    }
}
