//! Sail.LowerSail and Sail.RaiseSail through their RPCs: the flags on the way and at the end, and who is refused.

use std::sync::Arc;
use std::time::Duration;

use bevy_ecs::prelude::*;
use rsf_net::Packet;
use rsf_physics::{Quat, v3};
use rsf_proto::generated::protobuf as pb;
use serde_json::json;

use super::blueprints::{Extra, Lab, content};
use super::harness::{Harness, packets};
use crate::base::flags::{BROKEN, BUSY, RESERVED3, RESERVED12, RESERVED13};
use crate::building::defs::{BuildingDefs, Construction, DeployVolume, VolumeShape};
use crate::children::parenting::set_parent;
use crate::deployable::ctx;
use crate::entity::saved::Restored;

const SAIL: u32 = 0x7200_0031;
const BOAT: u32 = 0x7200_0032;
const WHEEL: u32 = 0x7200_0033;
const PRIVILEGE: u32 = 0x7200_0034;
const MOVING: i32 = BUSY | RESERVED3 | RESERVED12 | RESERVED13;
const RAISE: &str = "Sail.RaiseSail";
const LOWER: &str = "Sail.LowerSail";
const ROTATE_EFFECT: &str = "assets/test/sail-rotate.prefab";
const ROTATE_FX: u32 = 0x7200_0035;

fn prefab(id: u32, chain: &[&str], fields: serde_json::Value) -> serde_json::Value {
    json!({"prefabID": id, "path": format!("assets/test/{}.prefab", chain[0]), "type": chain[0], "typeChain": chain, "fields": fields})
}

fn lab() -> (Lab, Entity) {
    let sail = json!({"RaiseDuration": 2.5, "LowerDuration": 2.5, "WindBlockedCheckRadius": 0.5, "WindBlockedCheckDistance": 2.0,
        "sailRotateEffect": ROTATE_EFFECT});
    let prefabs = vec![
        prefab(SAIL, &["Sail", "DecayEntity", "BaseCombatEntity", "BaseEntity"], sail),
        prefab(BOAT, &["PlayerBoat", "BaseBoat", "BaseVehicle", "BaseMountable", "BaseCombatEntity", "BaseEntity"], json!({})),
        prefab(WHEEL, &["SteeringWheel", "BaseMountable", "BaseCombatEntity", "BaseEntity"], json!({})),
        prefab(PRIVILEGE, &["PlayerBoatPrivilege", "VehiclePrivilege", "SimplePrivilege", "BaseEntity"], json!({})),
    ];
    let mut l = Lab::joined(Harness::with_content(|_| {}, content(&Extra { prefabs, ..Default::default() })));
    let e = l.spawn(SAIL, 1.5);
    (l, e)
}

fn child(l: &mut Lab, e: Entity, parent: Entity) {
    set_parent(l.c.h.sim.world_mut(), e, Some(parent), 0, true, false);
}

/// The sail on a driven boat: one with nobody aboard raises it by itself.
fn aboard() -> (Lab, Entity, Entity) {
    let (mut l, e) = lab();
    let boat = l.spawn(BOAT, 3.0);
    child(&mut l, e, boat);
    ctx::set(l.c.h.sim.world_mut(), boat, crate::base::flags::RESERVED17, true);
    (l, e, boat)
}

/// `key` on the sail; its flags soon after and once the move is over.
fn moved(l: &mut Lab, e: Entity, key: &str) -> (i32, i32) {
    l.call(e, key, vec![]);
    l.c.h.advance(Duration::from_millis(100));
    let soon = ctx::flags(l.c.h.sim.world(), e) & MOVING;
    l.c.h.advance(Duration::from_millis(2600));
    (soon, ctx::flags(l.c.h.sim.world(), e) & MOVING)
}

#[test]
fn a_sail_is_lowered_and_raised() {
    let (mut l, e, _) = aboard();
    assert_eq!(moved(&mut l, e, RAISE), (0, 0), "already raised");
    assert_eq!(moved(&mut l, e, LOWER), (BUSY | RESERVED12, RESERVED3));
    assert_eq!(moved(&mut l, e, LOWER), (RESERVED3, RESERVED3), "already lowered");
    assert_eq!(moved(&mut l, e, RAISE), (BUSY | RESERVED13 | RESERVED3, 0));
}

/// Sail.Load's `Raise(null, instant: true)`: from the disk, not a running server's snapshot.
#[test]
fn a_sail_from_the_disk_comes_up_raised_whatever_it_was_doing() {
    for (saved, live, up) in [(BUSY | RESERVED12, false, 0), (RESERVED3, false, 0), (RESERVED3, true, RESERVED3)] {
        let (mut l, e, _) = aboard();
        let w = l.c.h.sim.world_mut();
        w.get_resource_or_init::<crate::gather::pins::SpawnPins>().live_save = live;
        ctx::set(w, e, saved, true);
        let rec = w.get::<Restored>(e).unwrap().0.clone();
        w.entity_mut(e).insert(crate::persist::load::SavedRecord(Box::new(rec)));
        crate::persist::load::post_load(w);
        assert_eq!(ctx::flags(w, e) & MOVING, up, "{saved:#x} {live}");
    }
}

/// Gives the sail one volume `ahead` of it that only a player blocks.
fn volume(l: &mut Lab, ahead: f32) {
    let shape = VolumeShape::Obb { center: v3(0.0, 1.0, ahead), size: v3(0.5, 1.5, 0.5) };
    let volumes = vec![DeployVolume {
        shape,
        position: v3(0.0, 0.0, 0.0),
        rotation: Quat::IDENTITY,
        layers: 1 << 17,
        ignore: 0,
        include_list: false,
        entity_list: vec![],
        entity_groups: vec![],
    }];
    let w = l.c.h.sim.world_mut();
    let c = Construction { prefab_id: SAIL, layer: 8, volumes, ..Default::default() };
    w.get_resource_or_init::<BuildingDefs>().constructions.insert(SAIL, Arc::new(c));
}

/// `RotateSail`: the sail's yaw after it, and what the player was sent of it (snapshots, effects).
fn rotated(l: &mut Lab, e: Entity) -> (f32, usize, usize) {
    let out = l.call(e, "Sail.RotateSail", vec![]);
    let w = l.c.h.sim.world();
    let id = ctx::net_id(w, e);
    let mine = |p: &&Packet| matches!(p, Packet::Entities(s) if s.entity.base_networkable.as_ref().is_some_and(|b| b.uid.0 == id));
    let fx = |p: &&Packet| matches!(p, Packet::Effect(f) if f.0.pooledstringid == ROTATE_FX && f.0.entity.0 == id);
    let sent = packets(&out, 1);
    let yaw = w.get::<crate::entity::Transform>(e).unwrap().rotation.y.round();
    (yaw, sent.iter().filter(mine).count(), sent.iter().filter(fx).count())
}

/// The player stands 1.5 m behind the sail. Vanilla's CanRotate wants the volumes of the turned sail blocked.
#[test]
fn a_raised_sail_turns_half_round_when_its_turned_volume_touches_something() {
    let (mut l, e, _) = aboard();
    l.c.h.sim.world_mut().resource_mut::<crate::truth::StringPool>().insert(ROTATE_EFFECT, ROTATE_FX);
    l.c.h.advance(Duration::from_millis(1000));
    assert_eq!(rotated(&mut l, e), (0.0, 0, 0), "no volumes");
    volume(&mut l, -1.5);
    assert_eq!(rotated(&mut l, e), (0.0, 0, 0), "turned, the volume is free");
    volume(&mut l, 1.5);
    assert_eq!(rotated(&mut l, e), (180.0, 1, 1));
    let turned = l.c.h.sim.world().get::<crate::weapons::world_object::Parented>(e).unwrap().local_rot;
    assert!(turned.y.abs() > 0.999, "{turned:?}");
    assert_eq!(rotated(&mut l, e), (180.0, 0, 0), "turned back, the volume is free");
}

#[test]
fn a_lowered_a_moving_and_a_boatless_sail_do_not_turn() {
    let (mut l, e, _) = aboard();
    volume(&mut l, 1.5);
    l.call(e, LOWER, vec![]);
    assert_eq!(rotated(&mut l, e).0, 0.0, "busy");
    l.c.h.advance(Duration::from_millis(2600));
    assert_eq!(rotated(&mut l, e).0, 0.0, "lowered");
    let (mut l, e) = lab();
    volume(&mut l, 1.5);
    assert_eq!(rotated(&mut l, e).0, 0.0, "no boat");
}

#[test]
fn a_moving_sail_takes_no_second_call() {
    let (mut l, e, _) = aboard();
    l.call(e, LOWER, vec![]);
    l.c.h.advance(Duration::from_millis(1500));
    l.call(e, LOWER, vec![]);
    l.c.h.advance(Duration::from_millis(1200));
    assert_eq!(ctx::flags(l.c.h.sim.world(), e) & MOVING, RESERVED3, "the first call's end, not the second's");
}

#[test]
fn a_sail_without_a_boat_or_on_a_dying_one_stays() {
    let (mut l, e) = lab();
    assert_eq!(moved(&mut l, e, LOWER), (0, 0));
    let (mut l, e, boat) = aboard();
    ctx::set(l.c.h.sim.world_mut(), boat, BROKEN, true);
    assert_eq!(moved(&mut l, e, LOWER), (0, 0));
}

#[test]
fn a_locked_boat_lets_only_the_authorized_move_its_sail() {
    let (mut l, e, boat) = aboard();
    let (wheel, privilege) = (l.spawn(WHEEL, 3.0), l.spawn(PRIVILEGE, 3.0));
    child(&mut l, wheel, boat);
    child(&mut l, privilege, wheel);
    let userid = ctx::userid(l.c.h.sim.world(), l.player);
    let record = |l: &mut Lab, code: &str, users: Vec<u64>| {
        let users = users.into_iter().map(|userid| pb::PlayerNameID { userid, ..Default::default() }).collect();
        let w = l.c.h.sim.world_mut();
        w.entity_mut(wheel).insert(Restored(pb::Entity {
            steering_wheel: Some(Box::new(pb::SteeringWheel { lock_code: Some(code.to_owned()), ..Default::default() })),
            ..Default::default()
        }));
        w.entity_mut(privilege).insert(Restored(pb::Entity {
            building_privilege: Some(Box::new(pb::BuildingPrivilege { users, ..Default::default() })),
            ..Default::default()
        }));
    };
    record(&mut l, "1234", vec![]);
    assert_eq!(moved(&mut l, e, LOWER), (0, 0));
    record(&mut l, "1234", vec![userid]);
    assert_eq!(moved(&mut l, e, LOWER), (BUSY | RESERVED12, RESERVED3));
    record(&mut l, "", vec![]);
    assert_eq!(moved(&mut l, e, RAISE), (BUSY | RESERVED13 | RESERVED3, 0), "no code, no lock");
}
