//! `BaseMountable.AttemptMount`'s way to the anchor and its distance (`checkPlayerLosOnMount`), worn clothes.

use std::sync::Arc;

use bevy_ecs::prelude::*;
use rsf_physics::library::{ColliderLibrary, Part, PartShape};
use rsf_physics::v3;
use serde_json::{Value, json};

use super::car_lift_car::spawn;
use super::damage_fixture::{Fight, player};
use super::held_tools::content_with;
use super::restrained::at;
use crate::math::Vec3;
use crate::physics::Physics;
use crate::vehicle::Mounted;

/// `checkPlayerLosOnMount`, within 1 m.
const STAND: u32 = 0x7720_0001;
/// The same without the check.
const STATIC: u32 = 0x7720_0002;
/// Something deployed to stand in the way.
const BOX: u32 = 0x7720_0003;

fn add_prefabs(entities: &mut Vec<Value>, components: &mut Vec<Value>) {
    for id in [STAND, STATIC, BOX] {
        let path = format!("assets/test/stand{id:x}.prefab");
        let chain: &[&str] = if id == BOX { &["BaseCombatEntity", "BaseEntity"] } else { &["MicrophoneStand", "BaseMountable", "BaseCombatEntity", "BaseEntity"] };
        entities.push(json!({"prefabID": id, "path": path, "type": chain[0], "typeChain": chain, "flags": 0,
            "fields": {"startHealth": 100.0, "maxMountDistance": 1.0, "checkPlayerLosOnMount": id == STAND, "mountLOSVertOffset": 0.5}}));
        let bounds = json!({"center": {"x": 0.0, "y": 0.5, "z": 0.0}, "extents": {"x": 0.2, "y": 0.5, "z": 0.2}});
        components.push(json!({"prefabID": id, "path": path, "bounds": bounds, "components": [
            {"$type": "MountPoints", "dismountPositions": [{"x": 2.0, "y": 0.0, "z": 0.0}]}]}));
    }
}

fn world() -> Fight {
    let mut library = ColliderLibrary::default();
    for id in [STAND, STATIC, BOX] {
        let shape = PartShape::Box { center: v3(0.0, 0.5, 0.0), size: v3(0.2, 1.0, 0.2) };
        library.insert_prefab(id, vec![Part { layer: 8, exclude_layers: 0, chain: Vec::new(), shape }]);
    }
    let mut content = content_with(add_prefabs);
    content.physics = Some(Physics { library: Arc::new(library), ..Physics::empty() });
    Fight::with(content)
}

fn place(f: &mut Fight, prefab: u32, ahead: f32) -> Entity {
    let at = Vec3::new(f.a_pos.x, f.a_pos.y, f.a_pos.z + ahead);
    spawn(f.h.sim.world_mut(), prefab, at, None)
}

fn mounts(f: &mut Fight, seat: Entity) -> bool {
    at(f, seat, "BaseMountable.RPC_WantsMount");
    let a = player(&f.h, 1);
    f.h.sim.world().get::<Mounted>(a).is_some_and(|m| m.seat == seat)
}

#[test]
fn a_stand_is_mounted_from_within_its_reach_only() {
    let mut f = world();
    let far = place(&mut f, STAND, 2.0);
    assert!(!mounts(&mut f, far), "2 m from the anchor, 1 allowed");
    let near = place(&mut f, STAND, -0.8);
    f.wait(0.5);
    assert!(mounts(&mut f, near));
}

#[test]
fn a_mount_without_the_check_is_taken_from_further_off() {
    let mut f = world();
    let far = place(&mut f, STATIC, 2.0);
    assert!(mounts(&mut f, far));
}

#[test]
fn a_deployed_thing_in_the_way_refuses_the_mount() {
    let mut f = world();
    let stand = place(&mut f, STAND, 0.9);
    // beside the line of sight, within the sweep's 0.25 m
    let at = Vec3::new(f.a_pos.x + 0.3, f.a_pos.y, f.a_pos.z + 0.5);
    let beside = spawn(f.h.sim.world_mut(), BOX, at, None);
    assert!(!mounts(&mut f, stand));
    crate::entity::kill::kill(f.h.sim.world_mut(), beside);
    f.wait(0.5);
    assert!(mounts(&mut f, stand));
}
