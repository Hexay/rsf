//! ElevatorStatic shafts: UpdateFloorPositions over the floors straight below the top (keeping the
//! top's lift), Save's floorList, and a disk load's rebuild a second after PostServerLoad.

use std::time::Duration;

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{Elevator as ProtoElevator, Entity as ProtoEntity};
use serde_json::{Value, json};

use super::damage_fixture::truth_files;
use super::harness::Harness;
use crate::base::flags::{self, RESERVED1, RESERVED3};
use crate::deployable::elevator::statics::{StaticFloors, StaticOwner, update_floor_positions};
use crate::deployable::elevator::{Elevator, static_load};
use crate::entity::{NetId, Networkable};
use crate::math::Vec3;
use crate::sim::Content;

const TOP: u32 = 1_033_358_365;
const FLOOR: u32 = 140_200_872;

fn prefab(id: u32, path: &str, top: bool) -> Value {
    json!({"prefabID": id, "path": path, "type": "ElevatorStatic",
        "typeChain": ["ElevatorStatic", "Elevator", "IOEntity", "DecayEntity", "BaseCombatEntity", "BaseEntity"],
        "fields": {"StaticTop": top}})
}

fn harness() -> Harness {
    let mut files = truth_files();
    let mut list: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    list.push(prefab(TOP, "assets/prefabs/deployable/elevator/static/elevator.static.top.prefab", true));
    list.push(prefab(FLOOR, "assets/prefabs/deployable/elevator/static/elevator.static.prefab", false));
    files[1] = Value::Array(list).to_string();
    Harness::with_content(|_| {}, Content { truth: crate::truth::parse(&files).unwrap(), ..Default::default() })
}

fn at(w: &mut World, id: u32, x: f32, y: f32) -> Entity {
    crate::entity::spawn::create_prefab(w, id, Vec3::new(x, y, 5.0), Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0)).unwrap()
}

/// A top at y 30 (its lift ref 77) over floors at 20 and 10, and one off to the side.
fn shaft(w: &mut World) -> (Entity, Entity, Entity, Entity) {
    let top = at(w, TOP, 0.0, 30.0);
    let (upper, lower, aside) = (at(w, FLOOR, 0.0, 20.0), at(w, FLOOR, 0.0, 10.0), at(w, FLOOR, 4.0, 15.0));
    flags::set_local(w, top, RESERVED1, true);
    w.entity_mut(top).insert(Elevator { floor: 0, lift: Some(NetId(77)), ..Default::default() });
    (top, upper, lower, aside)
}

fn floor(w: &World, e: Entity) -> Option<i32> {
    w.get::<Elevator>(e).map(|s| s.floor)
}

#[test]
fn update_floor_positions_numbers_the_floors_below_bottom_first_and_keeps_the_lift() {
    let mut h = harness();
    let w = h.sim.world_mut();
    let (top, upper, lower, aside) = shaft(w);
    update_floor_positions(w, upper);
    assert!(w.get::<StaticFloors>(upper).is_none(), "only the top traces");
    update_floor_positions(w, top);
    assert_eq!(w.get::<StaticFloors>(top), Some(&StaticFloors(vec![lower, upper])));
    assert_eq!((floor(w, lower), floor(w, upper), floor(w, top)), (Some(0), Some(1), Some(2)));
    assert_eq!(w.get::<Elevator>(top).unwrap().lift, Some(NetId(77)));
    assert_eq!(w.get::<StaticOwner>(lower), Some(&StaticOwner(top)));
    assert!(w.get::<StaticOwner>(aside).is_none());
}

#[test]
fn the_top_saves_its_floor_list_and_a_disk_load_rebuilds_it_a_second_after_post_server_load() {
    let mut h = harness();
    let w = h.sim.world_mut();
    let (top, upper, lower, _) = shaft(w);
    update_floor_positions(w, top);
    let mut msg = ProtoEntity::default();
    crate::deployable::elevator::save(w, top, &mut msg);
    let m = *msg.elevator.unwrap();
    let ids: Vec<u64> = [lower, upper].iter().map(|&e| w.get::<Networkable>(e).unwrap().id.0).collect();
    assert_eq!(m.floor_list.iter().map(|n| n.0).collect::<Vec<_>>(), ids);
    assert_eq!((m.floor, m.spawned_lift.0), (2, 77));

    w.entity_mut(top).remove::<StaticFloors>();
    flags::set_local(w, top, RESERVED3, true);
    static_load::load(w, top, &ProtoElevator { floor_display: 3, ..m });
    assert!(!flags::has(w, top, RESERVED3), "from disk the arrival pulse clears");
    assert_eq!(w.get::<static_load::FloorDisplay>(top), Some(&static_load::FloorDisplay(3)));
    static_load::post_server_load(w);
    assert!(w.get::<StaticFloors>(top).is_none());
    h.advance(Duration::from_millis(1100));
    assert_eq!(h.sim.world().get::<StaticFloors>(top), Some(&StaticFloors(vec![lower, upper])));
}
