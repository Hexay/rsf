//! Who is aboard a train car (`TrainCar.AnyPlayersOnTrainCar`): the players in `platformParentTrigger`'s
//! contents, through the physics step's enter and leave, whether or not it parents them.

use std::sync::Arc;

use bevy_ecs::prelude::Entity;
use rsf_proto::generated::global::NetworkableId;
use serde_json::{Value, json};

use super::damage_fixture;
use super::harness::Harness;
use super::invoke_effects::{WORKCART, live, stay};
use super::vehicle_decay_effects::{convar, decaying_for, dies_its_minutes_later, joined, workcart};
use crate::entity::player::Player;
use crate::entity::saved::Restored;
use crate::entity::{Networkable, Transform};
use crate::math::Vec3;
use crate::physics::Physics;
use crate::truth::Prefabs;
use crate::truth::field_poses::FieldPoses;
use crate::truth::parent_triggers;

const CAR: Vec3 = Vec3::new(5.0, 1.0, 5.0);
const CAB: &str = "ServerOnly/TrainTriggerParent";
/// Overlaps the cab from below: the pivot is outside the box, so `IsInside` refuses to parent.
const UNDER: Vec3 = CAR;
const LADDER: Vec3 = Vec3::new(1.0, 1.0, 5.0);
const AWAY: Vec3 = Vec3::new(5.0, 1.0, 60.0);

pub(super) fn trigger(ty: &str, path: &str, center: [f32; 3], size: [f32; 3]) -> Value {
    let v = |a: [f32; 3]| json!({"x": a[0], "y": a[1], "z": a[2]});
    json!({"$type": ty, "$path": path, "$interestLayers": 1 << 17, "parentSleepers": true, "Padding": 0.0, "intersectionMode": "PivotPoint",
        "$colliders": [{"$type": "BoxCollider", "center": v(center), "size": v(size), "rotation": {"x": 0.0, "y": 0.0, "z": 0.0, "w": 1.0}}]})
}

/// A live server whose workcart has a cab trigger from 0.5 m above its root and a ladder beside it.
fn trains() -> Harness {
    let mut h = live();
    convar(&mut h, "traincar.decayminutes", "3");
    // the backpack a death drops
    h.sim.world_mut().resource_mut::<Physics>().library = damage_fixture::content().physics.unwrap().library;
    let mut prefabs = h.sim.world_mut().resource_mut::<Prefabs>();
    let list = [
        trigger("TriggerParent", "Shared/Ladder Volumes/ladder_volume_01", [-4.0, 1.0, 0.0], [0.2, 0.8, 0.7]),
        trigger("TriggerParentEnclosed", CAB, [0.0, 2.5, 0.0], [3.0, 4.0, 12.0]),
    ];
    prefabs.get_mut(WORKCART).unwrap().components.parent_triggers = list.iter().filter_map(parent_triggers::parse).collect();
    let zero = json!(["00000000", "00000000", "00000000"]);
    let field = json!({"type": "TriggerParentEnclosed", "path": CAB, "activeSelf": true, "localPosition": zero,
        "localRotation": ["00000000", "00000000", "00000000", "3f800000"], "lossyScale": ["3f800000", "3f800000", "3f800000"]});
    let poses = json!({"prefabs": [{"path": "", "prefabID": WORKCART, "fields": {"platformParentTrigger": field}}]}).to_string();
    prefabs.field_poses = Arc::new(FieldPoses::from_json(&poses).unwrap());
    h
}

/// An awake player without a connection: a connected one within 30 m stops the decay by itself.
fn bot(h: &mut Harness, at: Vec3) -> Entity {
    let p = joined(h);
    h.disconnect(1);
    crate::entity::player::end_sleeping(h.sim.world_mut(), p);
    put(h, p, at);
    p
}

fn put(h: &mut Harness, p: Entity, at: Vec3) {
    let w = h.sim.world_mut();
    w.get_mut::<Transform>(p).unwrap().position = at;
    crate::entity::colliders::move_colliders(w, p);
}

fn contacts(h: &Harness, p: Entity) -> usize {
    h.sim.world().get::<Player>(p).unwrap().parent_triggers.inside.len()
}

fn parent(h: &Harness, p: Entity) -> Option<Entity> {
    crate::parent::of(h.sim.world(), p).map(|x| x.entity)
}

#[test]
fn a_player_the_cab_does_not_parent_keeps_the_car() {
    let mut h = trains();
    let car = workcart(&mut h, CAR);
    let p = bot(&mut h, UNDER);
    stay(&mut h, 300);
    assert_eq!((contacts(&h, p), parent(&h, p)), (1, None), "in the trigger, not its child");
    assert_eq!(decaying_for(&h, car), Some(0.0), "somebody is in its cab");
    put(&mut h, p, AWAY);
    dies_its_minutes_later(&mut h, &[car]);
    assert_eq!(contacts(&h, p), 0);
}

#[test]
fn a_player_on_the_ladder_only_does_not_keep_the_car() {
    let mut h = trains();
    let car = workcart(&mut h, CAR);
    let p = bot(&mut h, LADDER);
    stay(&mut h, 5);
    assert_eq!((contacts(&h, p), parent(&h, p)), (1, Some(car)), "the ladder's own trigger parents");
    stay(&mut h, 295);
    assert_eq!(decaying_for(&h, car), None);
}

#[test]
fn a_player_who_dies_aboard_is_out_of_the_cab_at_once() {
    let mut h = trains();
    let car = workcart(&mut h, CAR);
    let p = bot(&mut h, Vec3::new(5.0, 2.0, 5.0));
    stay(&mut h, 300);
    assert_eq!((contacts(&h, p), parent(&h, p), decaying_for(&h, car)), (1, Some(car), Some(0.0)));
    crate::combat::wounded::die(h.sim.world_mut(), p, None);
    assert_eq!((contacts(&h, p), parent(&h, p)), (0, None), "OnDied's RemoveFromTriggers");
    dies_its_minutes_later(&mut h, &[car]);
}

/// phase-terrainslice-s1: a flatbed module's trigger (`doClippingCheck`, itself its `associatedMountable`) parents
/// a player standing on it; only another entity's collider in the way refuses.
#[test]
fn an_associated_mountable_exempts_its_own_and_the_worlds_colliders_from_the_clip_test() {
    let parented = |associated: bool, owner: fn(u64, u64) -> u64| {
        let mut h = trains();
        let mut cab = trigger("TriggerParentEnclosed", CAB, [0.0, 2.5, 0.0], [3.0, 4.0, 12.0]);
        cab["doClippingCheck"] = json!(true);
        if associated {
            cab["$associatedMountable"] = json!("");
        }
        h.sim.world_mut().resource_mut::<Prefabs>().get_mut(WORKCART).unwrap().components.parent_triggers =
            parent_triggers::parse(&cab).into_iter().collect();
        let car = workcart(&mut h, CAR);
        let other = workcart(&mut h, AWAY);
        let [car_id, other_id] = [car, other].map(|e| h.sim.world().get::<Networkable>(e).unwrap().id.0);
        let at = rsf_physics::v3(5.0, 2.5, 5.0);
        h.sim.world().resource::<Physics>().world.add_dynamic(rsf_physics::Collider {
            geom: rsf_physics::Geom::Sphere { center: at, radius: 0.3 },
            layer: 0,
            owner: owner(car_id, other_id),
            px: None,
        });
        let p = bot(&mut h, Vec3::new(5.0, 2.0, 5.0));
        stay(&mut h, 5);
        assert_eq!(contacts(&h, p), 1);
        parent(&h, p) == Some(car)
    };
    assert!(!parented(false, |car, _| car), "without one, any collider refuses");
    assert!(parented(true, |car, _| car), "its own");
    assert!(parented(true, |_, _| 0), "the world's");
    assert!(!parented(true, |_, other| other), "another entity's");
}

/// combat6-fire-s28: a sleeper on a submarine (`parentSleepers` off) wakes in place and stays unparented.
#[test]
fn a_sleeper_waking_in_a_trigger_is_parented_once_it_or_the_trigger_moves() {
    let inside = Vec3::new(5.0, 2.0, 5.0);
    let woken = || {
        let mut h = trains();
        let mut cab = trigger("TriggerParentEnclosed", CAB, [0.0, 2.5, 0.0], [3.0, 4.0, 12.0]);
        cab["parentSleepers"] = json!(false);
        h.sim.world_mut().resource_mut::<Prefabs>().get_mut(WORKCART).unwrap().components.parent_triggers =
            parent_triggers::parse(&cab).into_iter().collect();
        let car = workcart(&mut h, CAR);
        let p = joined(&mut h);
        h.disconnect(1);
        put(&mut h, p, inside);
        stay(&mut h, 5);
        assert_eq!((contacts(&h, p), parent(&h, p)), (1, None), "asleep");
        crate::entity::player::end_sleeping(h.sim.world_mut(), p);
        stay(&mut h, 5);
        assert_eq!((contacts(&h, p), parent(&h, p)), (1, None), "awake, nothing moved");
        (h, p, car)
    };
    let (mut h, p, car) = woken();
    put(&mut h, p, Vec3::new(5.0, 2.0, 5.01));
    stay(&mut h, 2);
    assert_eq!(parent(&h, p), Some(car), "the player moved");
    let (mut h, p, car) = woken();
    h.sim.world_mut().get_mut::<Transform>(car).unwrap().position.z += 0.1;
    stay(&mut h, 2);
    assert_eq!(parent(&h, p), Some(car), "the trigger moved");
    crate::entity::respawn::start_sleeping(h.sim.world_mut(), p);
    assert_eq!(parent(&h, p), None, "StartSleeping's RemoveFromTriggers, `parentSleepers` off");
    stay(&mut h, 5);
    assert_eq!((contacts(&h, p), parent(&h, p)), (1, None), "asleep in it again");
}

/// combat6-fire-s28: a kicked player on a submarine (`parentSleepers` off) is unparented by OnDisconnected's StartSleeping.
#[test]
fn a_disconnect_in_a_trigger_that_parents_no_sleepers_unparents() {
    let after = |sleepers: bool| {
        let mut h = trains();
        let mut cab = trigger("TriggerParentEnclosed", CAB, [0.0, 2.5, 0.0], [3.0, 4.0, 12.0]);
        cab["parentSleepers"] = json!(sleepers);
        h.sim.world_mut().resource_mut::<Prefabs>().get_mut(WORKCART).unwrap().components.parent_triggers =
            parent_triggers::parse(&cab).into_iter().collect();
        let car = workcart(&mut h, CAR);
        let p = joined(&mut h);
        crate::entity::player::end_sleeping(h.sim.world_mut(), p);
        put(&mut h, p, Vec3::new(5.0, 2.0, 5.0));
        stay(&mut h, 5);
        assert_eq!(parent(&h, p), Some(car), "awake");
        h.disconnect(1);
        stay(&mut h, 1);
        (parent(&h, p), car)
    };
    assert_eq!(after(false).0, None);
    let (kept, car) = after(true);
    assert_eq!(kept, Some(car), "OnEntityLeave keeps a sleeper of a trigger that parents them");
}

#[test]
fn a_player_on_one_car_keeps_the_whole_train_until_asleep() {
    let mut h = trains();
    let p = bot(&mut h, Vec3::new(5.0, 2.0, 20.0));
    let [front, rear, lone] = [0.0, 20.0, 40.0].map(|z| workcart(&mut h, Vec3::new(5.0, 1.0, z)));
    let id = |h: &Harness, e: Entity| NetworkableId(h.sim.world().get::<Networkable>(e).unwrap().id.0);
    let (front_id, rear_id) = (id(&h, front), id(&h, rear));
    let w = h.sim.world_mut();
    w.get_mut::<Restored>(front).unwrap().0.base_train.get_or_insert_default().rear_coupling_id = rear_id;
    w.get_mut::<Restored>(rear).unwrap().0.base_train.get_or_insert_default().front_coupling_id = front_id;
    stay(&mut h, 300);
    assert_eq!([front, rear, lone].map(|e| decaying_for(&h, e)), [Some(0.0), Some(0.0), None]);
    crate::entity::respawn::start_sleeping(h.sim.world_mut(), p);
    dies_its_minutes_later(&mut h, &[front, rear]);
}
