//! `DeployVolume.Check` against the map's Prevent_Building colliders: a workbench deployed into a
//! monument's tagged volume is refused with "Cannot build this close to {monument}" (no token),
//! an untagged one with "Not enough space", and outside both it deploys.

use std::sync::Arc;

use rsf_physics::library::{ColliderMarks, PreventTag};
use rsf_physics::{Collider, Geom, Obb, Quat, Vec3, v3 as pv3};

use super::building::{aim, h};
use super::building_fixture::*;
use super::building_harness::*;
use super::harness::Harness;

/// A builder at the origin with Prevent_Building boxes `(center x, monument)` 1 m wide, 4 m tall.
fn builder_with_prevent(zones: &[(f32, &str)]) -> Builder {
    let mut c = content(&[]);
    let world = &mut c.physics.as_mut().unwrap().world;
    let volumes = zones
        .iter()
        .map(|&(x, name)| {
            let geom = Geom::Box(Obb {
                center: pv3(x, h(x), 0.0),
                rotation: Quat::IDENTITY,
                half: pv3(0.5, 2.0, 0.5),
            });
            (Collider { geom, layer: 29, owner: 0, px: None }, PreventTag { monument: name.to_owned(), ..Default::default() })
        })
        .collect();
    Arc::get_mut(world).unwrap().set_prevent_building(volumes);
    let spawn = [0.0, h(0.0), 0.0];
    Builder::new(Harness::with_content(
        |c| c.spawn_point = Some((spawn, Some(0.0))),
        c,
    ))
}

/// `SocketMod.FailedPhrase` as the mortar's legs have it: a token, no text of its own.
#[test]
fn a_failed_socket_mod_says_its_tokens_english_text() {
    let c = content_rebaked("workbench1.deployed.prefab", |p| {
        let f = &mut p["sockets"][0]["mods"][0]["fields"];
        f["withinDegrees"] = 0.0.into();
        f["FailedPhrase"] = serde_json::json!({
            "token": "error_mortar_uneven_ground", "legacyEnglish": "", "english": "The mortar must be deployed on even ground"
        });
    });
    let mut b = Builder::new(Harness::with_content(|c| c.spawn_point = Some(([0.0, h(0.0), 0.0], Some(0.0))), c));
    let (spawned, cmds) = deploy_workbench(&mut b, 3.0);
    assert!(!spawned);
    assert!(cmds.contains(&toast("The mortar must be deployed on even ground", "error_mortar_uneven_ground")), "{cmds:?}");
}

/// A workbench whose legs want what the mortar's do.
fn mortar_legged() -> crate::sim::Content {
    content_rebaked("workbench1.deployed.prefab", |p| {
        for m in p["sockets"][0]["mods"].as_array_mut().unwrap() {
            if m["type"] == "SocketMod_AreaCheck" {
                m["fields"]["layerMask"]["m_Bits"] = 10_551_296.into();
            }
        }
    })
}

/// A pool table's seat a replay places from its snapshot (vehicles-gunpairing 22963) has its prefab's trigger.
#[test]
fn an_entity_placed_from_its_snapshot_refuses_by_its_trigger() {
    use rsf_physics::library::{Part, PartShape};
    use rsf_proto::generated::{protobuf, unityengine};
    const SEAT: u32 = 1;
    let mut c = mortar_legged();
    let part = Part { layer: 27, exclude_layers: 0, chain: Vec::new(), shape: PartShape::Sphere { center: pv3(0.0, 0.0, 0.0), radius: 0.25 } };
    Arc::get_mut(&mut c.physics.as_mut().unwrap().library).unwrap().insert_triggers(SEAT, vec![part]);
    let mut b = Builder::new(Harness::with_content(|c| c.spawn_point = Some(([0.0, h(0.0), 0.0], Some(0.0))), c));
    let pos = unityengine::Vector3 { x: 7.0, y: h(3.0), z: 0.0 };
    let msg = protobuf::Entity { base_entity: Some(Box::new(protobuf::BaseEntity { pos, ..Default::default() })), ..Default::default() };
    crate::entity::snapshot_spawn::spawn_solid(b.h.sim.world_mut(), 999_999, SEAT, msg, None);
    let (spawned, cmds) = deploy_workbench(&mut b, 3.0);
    assert!(!spawned);
    assert!(cmds.contains(&toast("Cannot deploy near a large vehicle", "error_invalidarea_vehiclelarge")), "{cmds:?}");
}

/// A workbench as [`mortar_legged`], beside a Vehicle_Large trigger `far` metres off.
fn workbench_near_a_large_vehicles_trigger(far: f32) -> (bool, Vec<String>) {
    let c = mortar_legged();
    let geom = Geom::Sphere { center: pv3(3.0 + far, h(3.0), 0.0), radius: 0.5 };
    c.physics.as_ref().unwrap().world.add_trigger(Collider { geom, layer: 27, owner: 0, px: None });
    let mut b = Builder::new(Harness::with_content(|c| c.spawn_point = Some(([0.0, h(0.0), 0.0], Some(0.0))), c));
    deploy_workbench(&mut b, 3.0)
}

#[test]
fn a_large_vehicles_trigger_within_five_metres_refuses() {
    let (spawned, cmds) = workbench_near_a_large_vehicles_trigger(6.0);
    assert!(spawned, "{cmds:?}");
    let (spawned, cmds) = workbench_near_a_large_vehicles_trigger(4.0);
    assert!(!spawned);
    assert!(cmds.contains(&toast("Cannot deploy near a large vehicle", "error_invalidarea_vehiclelarge")), "{cmds:?}");
}

fn deploy_workbench(b: &mut Builder, x: f32) -> (bool, Vec<String>) {
    let held = b.hold("workbench1");
    let normal: Vec3 = pv3(-0.05, 1.0, 0.0).normalize_or_zero();
    let m = aim(b, WORKBENCH, pv3(x, h(x), 0.0), normal, 0.0);
    let ps = b.place(held, &m);
    (snapshot(&ps, WORKBENCH).is_some(), commands(&ps))
}

fn toast(english: &str, token: &str) -> String {
    format!("gametip.showtoast_translated \"5\" {token:?} {english:?} \"False\"")
}

#[test]
fn a_monument_prevent_building_volume_names_the_monument() {
    let mut b = builder_with_prevent(&[(3.0, "Harbor")]);
    let (spawned, cmds) = deploy_workbench(&mut b, 3.0);
    assert!(!spawned);
    assert!(
        cmds.contains(&toast("Cannot build this close to Harbor", "")),
        "{cmds:?}"
    );
    assert!(b.spawned(WORKBENCH).is_empty());
}

#[test]
fn an_untagged_prevent_building_volume_is_not_enough_space() {
    let mut b = builder_with_prevent(&[(3.0, "")]);
    let (spawned, cmds) = deploy_workbench(&mut b, 3.0);
    assert!(!spawned);
    assert!(
        cmds.contains(&toast("Not enough space", "error_notenoughspace")),
        "{cmds:?}"
    );
}

/// A workbench deployed inside an entity with one Prevent_Building collider per `ColliderInfo` flags.
fn workbench_in_entity(flags: &[i32]) -> (bool, Vec<String>) {
    use crate::entity::{NetId, Networkable, Transform};
    use rsf_physics::library::{Part, PartShape};
    const PORTAL: u32 = 1;
    let mut c = content(&[]);
    let sphere = Part {
        layer: 29,
        exclude_layers: 0,
        chain: Vec::new(),
        shape: PartShape::Sphere { center: pv3(0.0, 0.0, 0.0), radius: 2.0 },
    };
    let phys = c.physics.as_mut().unwrap();
    let library = Arc::get_mut(&mut phys.library).unwrap();
    library.set_prevent(PORTAL, flags.iter().map(|_| (sphere.clone(), String::new())).collect());
    library.set_prevent_marks(PORTAL, flags.iter().map(|&flags| ColliderMarks { flags, ignore_wire_check: false }).collect());
    let mut b = Builder::new(Harness::with_content(
        |c| c.spawn_point = Some(([0.0, h(0.0), 0.0], Some(0.0))),
        c,
    ));
    let net = Networkable { id: NetId(999_999), prefab_id: PORTAL, group: None, creation_frame: 0 };
    let tf = Transform { position: crate::math::Vec3::new(3.0, h(3.0), 0.0), rotation: crate::math::Vec3::ZERO };
    b.h.sim.world_mut().spawn((net, tf));
    deploy_workbench(&mut b, 3.0)
}

/// `ColliderInfo.Flags`.
const ONLY_BLOCK_BUILDING_BLOCK: i32 = 0x20;
const ONLY_BLOCK_DEPLOYABLES: i32 = 0x200;

#[test]
fn an_entity_prevent_building_collider_is_not_enough_space() {
    let (spawned, cmds) = workbench_in_entity(&[0]);
    assert!(!spawned);
    assert!(cmds.contains(&toast("Not enough space", "error_notenoughspace")), "{cmds:?}");
}

#[test]
fn a_deployable_passes_a_collider_that_only_blocks_building_blocks() {
    let (spawned, cmds) = workbench_in_entity(&[ONLY_BLOCK_BUILDING_BLOCK]);
    assert!(spawned, "{cmds:?}");
    assert!(!workbench_in_entity(&[ONLY_BLOCK_DEPLOYABLES]).0);
}

#[test]
fn a_skipped_collider_does_not_hide_the_next_one() {
    assert!(!workbench_in_entity(&[ONLY_BLOCK_BUILDING_BLOCK, 0]).0);
}

#[test]
fn wires_are_refused_in_a_prevent_building_zone_unless_it_is_tagged_ignore_wire_check() {
    for ignore_wire_check in [false, true] {
        let mut c = content(&[]);
        let geom = Geom::Box(Obb { center: pv3(0.0, h(0.0), 0.0), rotation: Quat::IDENTITY, half: pv3(2.0, 5.0, 2.0) });
        let zone = (Collider { geom, layer: 29, owner: 0, px: None }, PreventTag { ignore_wire_check, ..Default::default() });
        Arc::get_mut(&mut c.physics.as_mut().unwrap().world).unwrap().set_prevent_building(vec![zone]);
        let b = Builder::new(Harness::with_content(|c| c.spawn_point = Some(([0.0, h(0.0), 0.0], Some(0.0))), c));
        let me = b.player();
        assert_eq!(crate::io::wire_check::can_player_use_wires(b.h.sim.world(), me), ignore_wire_check);
    }
}

#[test]
fn outside_the_volume_the_workbench_deploys() {
    let mut b = builder_with_prevent(&[(-3.0, "Harbor")]);
    let (spawned, cmds) = deploy_workbench(&mut b, 3.0);
    assert!(spawned, "{cmds:?}");
}
