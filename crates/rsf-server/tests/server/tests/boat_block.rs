//! Boat building blocks through `DoPlace` in a station's edit mode: a hull on the netting, who is refused, and what
//! the station does with it. The hull's records are the 26139947 dump's, trimmed; colliders are boxes.

use bevy_ecs::prelude::Entity;
use rsf_physics::library::{Part, PartShape};
use rsf_physics::{Vec3, v3 as pv3};
use serde_json::{Value, json};

use super::building::{aim, h};
use super::building_fixture::{WOOD, content_patched};
use super::building_harness::*;
use super::harness::Harness;
use crate::base::flags::{BUSY, ON};
use crate::building::source::BuildingSource;
use crate::deployable::ctx;

const HULL: u32 = 1_540_660_144;
const STATION: u32 = 75_540_915;
const HULL_PATH: &str = "assets/prefabs/building boat/hull.square/hull_square.prefab";
const SKIN: u32 = 2_522_272_794;
const SKIN_PATH: &str = "assets/prefabs/building boat/hull.square/hull_square.wood.prefab";
/// Where the station stands: beside the player, who is just outside its build area.
const AT: Vec3 = pv3(0.0, 6.2, 1.5);
const NETTING_Y: f32 = 6.2 - 0.7;

fn entity(id: u32, path: &str, chain: &[&str], fields: Value) -> Value {
    json!({"prefabID": id, "path": path, "type": chain[0], "typeChain": chain, "fields": fields})
}

fn records() -> Vec<Value> {
    vec![
        entity(
            HULL,
            HULL_PATH,
            &["BoatBuildingBlock", "BuildingBlock", "StabilityEntity", "DecayEntity", "BaseCombatEntity", "BaseEntity"],
            json!({"ContributingHealth": 75.0, "Hull": true, "grounded": true}),
        ),
        entity(
            STATION,
            "assets/test/station.prefab",
            &["BoatBuildingStation", "DecayEntity", "BaseCombatEntity", "BaseEntity"],
            json!({"IsStatic": false, "startHealth": 500.0}),
        ),
    ]
}

fn source() -> BuildingSource {
    let half = std::f32::consts::FRAC_1_SQRT_2;
    let q = json!({"x": -half, "y": 0.0, "z": 0.0, "w": half});
    let zero = json!({"x": 0.0, "y": 0.0, "z": 0.0});
    let name = "hull_square/sockets/terrain";
    let truth = json!({
        "grades": [{"$name": "wood_boat_hull", "type": "Wood", "skin": 0, "baseHealth": 250.0,
            "baseCost": [{"amount": 300.0, "ignoreInTutorial": false, "isBP": false, "itemDef": "item:wood"}], "alwaysUnlock": false}],
        "constructions": [{"$prefab": HULL_PATH, "$prefabID": HULL, "isBuildingBlock": true, "canBypassBuildingPermission": false,
            "canPlaceOnRoads": false, "canRotateAfterPlacement": false, "checkVolumeOnRotate": false, "maxplaceDistance": 4.0,
            "holdToPlaceDuration": 0.0, "forceY": false, "forceYValue": 0.0, "enforceLineOfSightCheckAgainstParentEntity": false,
            "alternativeLOSChecks": false, "alternativeLOSPositions": [], "rotationAmount": zero, "placeEffect": null,
            "info": {"name": "Square Hull"}, "costMultiplier": 1.0, "healthMultiplier": 1.0, "checkVolumeOnUpgrade": true,
            "grades": [{"costToBuild": [{"amount": 300.0, "item": "wood"}], "grade": "Wood", "gradeAsset": "wood_boat_hull",
                "maxHealth": 250.0, "protection": null, "skin": 0, "skinObject": SKIN_PATH}],
            "sockets": [{"$type": "Socket_BoatBuildingNetting", "$localPosition": zero, "$localRotation": q, "$worldPosition": zero,
                "$worldRotation": q, "$name": name, "socketName": name, "alignToNormal": false, "male": true,
                "selectCenter": {"x": 0.0, "y": 0.0, "z": 1.0}, "selectSize": {"x": 2.0, "y": 0.1, "z": 2.0}}]}],
    });
    let id = [0.0, 0.0, 0.0, 1.0];
    let at = |ty: &str, pos: [f32; 3], fields: Value| json!({"type": ty, "pos": pos, "rot": id, "grouping": null, "fields": fields});
    let point = |x: f32, z: f32| at("SocketMod_BoatBuildingNettingPoint", [x, -2.6, z], json!({}));
    let sphere = json!({"sphereRadius": 3.02, "layerMask": {"m_Bits": 1 << 23}, "wantsCollide": 1});
    let bake = json!({"prefabs": [{"path": HULL_PATH, "prefabID": HULL, "proximities": [], "shell": null, "deployable": null,
        "entity": {"type": "BoatBuildingBlock", "layer": 27, "grounded": 1,
            "bounds": {"m_Center": {"x": 0.0, "y": -1.4, "z": 0.0}, "m_Extent": {"x": 1.4, "y": 1.4, "z": 1.4}}},
        "sockets": [{"type": "Socket_BoatBuildingNetting", "pos": [0.0, 0.0, 0.0], "rot": [-half, 0.0, 0.0, half],
            "fields": {"socketName": name, "male": 1},
            "mods": [point(1.5, -1.5), point(-1.5, -1.5), point(-1.5, 1.5), point(1.5, 1.5),
                at("SocketMod_BoatBuildingNetting", [0.0, -1.05, 0.0], sphere)]}],
        "volumes": [at("DeployVolumeRequireBoatBuildingVolume", [0.0; 3],
            json!({"PointPositions": [[-1.5, 0.1, 1.5], [1.5, 0.1, 1.5], [1.5, 0.1, -1.5], [-1.5, 0.1, -1.5]]}))]}]});
    BuildingSource::parse(&truth.to_string(), Some(&bake.to_string())).unwrap()
}

/// A joined player with wood; without `area` the station's build area trigger is missing.
fn lab(area: bool) -> (Builder, Entity) {
    let patch = |files: &mut [String]| {
        let mut e: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
        e.extend(records());
        files[1] = Value::Array(e).to_string();
        let mut pool: Value = serde_json::from_str(&files[0]).unwrap();
        pool["byName"][SKIN_PATH] = json!(SKIN);
        files[0] = pool.to_string();
        let mut comps: Value = serde_json::from_str(&files[2]).unwrap();
        let bounds = json!({"center": {"x": 0.0, "y": 0.34, "z": 0.0}, "extents": {"x": 1.0, "y": 1.0, "z": 1.0}});
        comps["prefabs"].as_array_mut().unwrap().push(json!({"prefabID": STATION, "bounds": bounds, "components": []}));
        files[2] = comps.to_string();
    };
    let mut c = content_patched(&[], patch);
    let src = source();
    c.building.constructions.extend(crate::building::load::defs(&src, &c.truth.items).constructions);
    let blocks = crate::stability::BlockDefs::from_source(&src, &Value::Array(records()).to_string()).unwrap();
    c.blocks.0.extend(blocks.0);
    let phys = c.physics.as_mut().unwrap();
    let part = |layer: u8, center: Vec3, size: Vec3| Part { layer, exclude_layers: 0, chain: vec![], shape: PartShape::Box { center, size } };
    let library = std::sync::Arc::get_mut(&mut phys.library).unwrap();
    library.insert_prefab(STATION, vec![part(8, pv3(0.0, 0.5, 0.0), pv3(2.0, 1.0, 2.0)), part(23, pv3(0.0, -0.7, -18.0), pv3(17.5, 0.002, 32.5))]);
    library.insert_prefab(SKIN, vec![part(27, pv3(0.0, -1.4, 0.0), pv3(3.0, 2.8, 3.0))]);
    let mut b = Builder::new(Harness::with_content(|c| c.spawn_point = Some(([0.0, h(0.0), 0.0], Some(0.0))), c));
    b.give_main("wood", 700);
    let w = b.h.sim.world_mut();
    let one = crate::math::Vec3::new(1.0, 1.0, 1.0);
    let station = crate::entity::spawn::spawn_prefab(w, STATION, AT.into(), crate::math::Vec3::ZERO, one).unwrap();
    crate::lifecycle::server_init(w, station);
    if area {
        // The fixture's library has no trigger sidecar.
        let obb = crate::deployable::boat_station::build_area_obb(w, station, 0.0).unwrap();
        let geom = rsf_physics::Geom::Box(rsf_physics::Obb { center: obb.position, rotation: rsf_physics::Quat::IDENTITY, half: obb.extents });
        let owner = ctx::net_id(w, station);
        w.resource::<crate::physics::Physics>().world.add_trigger(rsf_physics::Collider { geom, layer: 18, owner, px: None });
    }
    (b, station)
}

/// `DoPlace` of a hull at `at`.
fn place(b: &mut Builder, at: Vec3) -> Vec<rsf_net::Packet> {
    let held = b.hold("building.planner");
    let m = aim(b, HULL, at, pv3(0.0, 1.0, 0.0), 0.0);
    b.place(held, &m)
}

const SPOT: Vec3 = pv3(0.0, NETTING_Y, -3.0);

#[test]
fn a_hull_is_placed_on_the_netting_and_paid_for() {
    let (mut b, _) = lab(true);
    let ps = place(&mut b, SPOT);
    let hull = snapshot(&ps, HULL).unwrap_or_else(|| panic!("no hull: {:?}", commands(&ps)));
    assert_eq!(hull.base_combat.as_deref().unwrap().health, 75.0, "ContributingHealth, not the grade's 250");
    assert_eq!(hull.building_block.as_deref().unwrap().grade, 1);
    assert!(hull.decay_entity.as_deref().unwrap().building_id != 0);
    assert!(hull.boat_building_block.is_none(), "damageTaken is for the disk");
    assert_eq!(b.amount(WOOD), 400);
}

#[test]
fn a_hull_needs_the_netting_and_the_build_area() {
    let (mut b, _) = lab(false);
    assert!(snapshot(&place(&mut b, SPOT), HULL).is_none(), "outside every build area");

    let (mut b, station) = lab(true);
    ctx::set(b.h.sim.world_mut(), station, ON, false);
    let ps = place(&mut b, SPOT);
    assert!(snapshot(&ps, HULL).is_none(), "no netting outside edit mode");
    assert!(commands(&ps).iter().any(|c| c.contains("error_placement_needs_netting")), "{:?}", commands(&ps));
    assert_eq!(b.amount(WOOD), 700);
}

#[test]
fn a_station_with_a_hull_stays_in_edit_mode_until_it_is_cleared() {
    let (mut b, station) = lab(true);
    place(&mut b, SPOT);
    call(&mut b, station, "BoatBuildingStation.FinishBuilding");
    assert!(ctx::has(b.h.sim.world(), station, ON), "a hull alone is no boat");
    call(&mut b, station, "BoatBuildingStation.ClearArea");
    assert!(b.spawned(HULL).is_empty());
    call(&mut b, station, "BoatBuildingStation.FinishBuilding");
    assert!(!ctx::has(b.h.sim.world(), station, ON));
}

/// The station's RPC past its edit cooldown.
fn call(b: &mut Builder, station: Entity, key: &str) {
    b.h.advance(std::time::Duration::from_secs(6));
    let name_id = *crate::rpc_surface::by_id().iter().find(|(_, d)| d.iter().any(|d| d.key == key)).unwrap().0;
    let entity = ctx::net_id(b.h.sim.world(), station);
    let rpc = rsf_net::RpcMessage { entity, name_id, args: vec![] };
    assert!(!ctx::has(b.h.sim.world(), station, BUSY), "{key}: still cooling down");
    b.h.send(1, rsf_net::Payload::encode(&rpc).unwrap());
    b.h.advance(std::time::Duration::from_millis(200));
    assert!(ctx::has(b.h.sim.world(), station, BUSY), "{key} did not run");
}

#[test]
fn a_killed_station_takes_its_hulls() {
    let (mut b, station) = lab(true);
    place(&mut b, SPOT);
    assert_eq!(b.spawned(HULL).len(), 1);
    crate::entity::kill::kill(b.h.sim.world_mut(), station);
    assert!(b.spawned(HULL).is_empty());
}
