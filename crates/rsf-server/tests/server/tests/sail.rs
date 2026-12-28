//! Sail.LowerSail and Sail.RaiseSail through their RPCs: the flags on the way and at the end, and who is refused.

use std::time::Duration;

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf as pb;
use serde_json::json;

use super::blueprints::{Extra, Lab, content};
use super::harness::Harness;
use crate::base::flags::{BROKEN, BUSY, RESERVED3, RESERVED12, RESERVED13};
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

fn prefab(id: u32, chain: &[&str], fields: serde_json::Value) -> serde_json::Value {
    json!({"prefabID": id, "path": format!("assets/test/{}.prefab", chain[0]), "type": chain[0], "typeChain": chain, "fields": fields})
}

fn lab() -> (Lab, Entity) {
    let sail = json!({"RaiseDuration": 2.5, "LowerDuration": 2.5, "WindBlockedCheckRadius": 0.5, "WindBlockedCheckDistance": 2.0});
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

fn aboard() -> (Lab, Entity, Entity) {
    let (mut l, e) = lab();
    let boat = l.spawn(BOAT, 3.0);
    child(&mut l, e, boat);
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
