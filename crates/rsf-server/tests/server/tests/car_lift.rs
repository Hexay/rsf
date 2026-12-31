//! The car lift's record and its player zone (`deployable::car_lift`).

use std::time::Duration;

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, VehicleLift};
use serde_json::{Value, json};

use super::damage_fixture::{player, truth_files};
use super::harness::Harness;
use crate::deployable::car_lift;
use crate::math::Vec3;
use crate::persist::load::SavedRecord;
use crate::sim::Content;

const LIFT: u32 = 428_217_161;
/// `Flag_PlayerObstructing` (Reserved10).
const OBSTRUCTED: i32 = rsf_io::graph::RESERVED10;

fn harness() -> Harness {
    let path = "assets/prefabs/deployable/modular car lift/electrical.modularcarlift.deployed.prefab";
    let mut files = truth_files();
    let mut list: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    list.push(json!({"prefabID": LIFT, "path": path, "type": "ModularCarGarage",
        "typeChain": ["ModularCarGarage", "ContainerIOEntity", "IOEntity", "DecayEntity", "BaseCombatEntity", "BaseEntity"],
        "fields": {"playerTrigger": "TriggerBase:NoPlayerZone"}}));
    files[1] = Value::Array(list).to_string();
    let (zero, one, id) = (json!({"x": 0.0, "y": 0.0, "z": 0.0}), json!({"x": 1.0, "y": 1.0, "z": 1.0}), json!({"x": 0.0, "y": 0.0, "z": 0.0, "w": 1.0}));
    let zone = json!({"$type": "TriggerBase", "$path": "NoPlayerZone", "$name": "NoPlayerZone", "$active": true, "$enabled": true,
        "$inactiveSelf": [], "$interestLayers": 131_072, "$layer": 18, "$lossyScale": one, "$position": zero, "$rotation": id,
        "$colliders": [{"$type": "BoxCollider", "center": {"x": 0.0, "y": 1.38368869, "z": 0.0}, "enabled": true, "isTrigger": true,
            "lossyScale": one, "rotation": id, "size": {"x": 7.0, "y": 2.76737738, "z": 2.325}}]});
    files[2] = json!({"prefabs": [{"prefabID": LIFT, "path": path, "$rootScale": one, "components": [zone]}]}).to_string();
    Harness::with_content(|_| {}, Content { truth: crate::truth::parse(&files).unwrap(), ..Default::default() })
}

fn lift(w: &mut World, at: Vec3) -> Entity {
    crate::entity::spawn::create_entity(w, LIFT, at, Vec3::ZERO).unwrap()
}

fn saved(w: &World, e: Entity) -> Option<VehicleLift> {
    let mut msg = ProtoEntity::default();
    car_lift::save(w, e, &mut msg);
    msg.vehicle_lift.map(|m| *m)
}

fn obstructed(w: &World, e: Entity) -> bool {
    crate::base::flags::has(w, e, OBSTRUCTED)
}

#[test]
fn a_new_lift_saves_an_empty_platform() {
    let mut h = harness();
    let w = h.sim.world_mut();
    let e = lift(w, Vec3::new(0.0, 30.0, 0.0));
    assert_eq!(saved(w, e), Some(VehicleLift::default()), "vehicleLift is always written");
}

#[test]
fn a_loaded_lift_starts_empty_unless_the_save_is_a_running_servers() {
    let mut h = harness();
    let w = h.sim.world_mut();
    let e = lift(w, Vec3::new(0.0, 30.0, 0.0));
    let was = VehicleLift { platform_is_occupied: true, editable_occupant: true, driveable_occupant: false, occupant_lock_state: 2 };
    let record = ProtoEntity { vehicle_lift: Some(Box::new(was.clone())), ..Default::default() };
    w.entity_mut(e).remove::<car_lift::CarLift>().insert(SavedRecord(Box::new(record)));
    car_lift::server_init(w, e);
    assert_eq!(saved(w, e), Some(VehicleLift::default()));
    let mut pins = crate::gather::pins::SpawnPins::default();
    pins.live_save = true;
    w.insert_resource(pins);
    w.entity_mut(e).remove::<car_lift::CarLift>();
    car_lift::server_init(w, e);
    assert_eq!(saved(w, e), Some(was));
}

#[test]
fn a_player_in_the_zone_obstructs_the_lift_until_the_lift_is_clear() {
    let mut h = harness();
    h.join(1, 1);
    let p = player(&h, 1);
    let w = h.sim.world_mut();
    let at = w.get::<crate::entity::Transform>(p).unwrap().position;
    let near = lift(w, at);
    let far = lift(w, Vec3::new(at.x + 20.0, at.y, at.z));
    for _ in 0..20 {
        h.advance(Duration::from_millis(50));
    }
    let w = h.sim.world_mut();
    assert!(obstructed(w, near) && !obstructed(w, far), "only the zone the player stands in");
    w.get_mut::<crate::entity::Transform>(near).unwrap().position.x += 40.0;
    for _ in 0..20 {
        h.advance(Duration::from_millis(50));
    }
    assert!(!obstructed(h.sim.world_mut(), near), "nobody in it any more");
}

/// A step's trigger pass precedes its frame's messages: who walks in with them is seen by the next step, and the lift's
/// FixedUpdate after that one says so (accept-everyday-v10a #37).
#[test]
fn a_player_walking_in_during_a_steps_frame_obstructs_the_lift_two_steps_later() {
    const FIXED: Duration = Duration::from_micros(62_500);
    let mut h = harness();
    h.join(1, 1);
    let at = h.sim.world().get::<crate::entity::Transform>(player(&h, 1)).unwrap().position;
    let (mut ticks, _) = h.wake(1, at);
    // the zone ends 1.1625 m from the lift, the player's side is 0.5 m from its middle
    let e = lift(h.sim.world_mut(), Vec3::new(at.x, at.y, at.z + 1.75));
    let w = h.sim.world_mut();
    let frame = w.resource::<crate::sim::SimTime>().frame;
    w.insert_resource(crate::determinism::start::StartFrame { frame, dt: FIXED.as_secs_f64() });
    for _ in 0..20 {
        h.advance(FIXED);
    }
    assert!(!obstructed(h.sim.world(), e), "outside");
    h.now += FIXED;
    h.send(1, super::harness::tick(&mut ticks, Vec3::new(at.x, at.y, at.z + 0.2), Vec3::ZERO));
    assert!(h.sim.world().get::<crate::entity::Transform>(player(&h, 1)).unwrap().position.z > at.z + 0.1, "the step inside counted");
    h.advance(FIXED);
    assert!(!obstructed(h.sim.world(), e), "the next step has only just seen it");
    h.advance(FIXED);
    assert!(obstructed(h.sim.world(), e));
}
