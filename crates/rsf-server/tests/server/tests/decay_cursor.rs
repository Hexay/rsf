//! `ServerBuildingManager.Cycle`'s place in a replay: the recorded list order and cursors, one cycle per recorded frame.

use std::time::Duration;

use bevy_ecs::prelude::*;
use serde_json::json;

use super::harness::Harness;
use crate::building::BuildingManager;
use crate::clocks::frames::VanillaFrames;
use crate::entity::{NetId, NetIndex};
use crate::privilege::cycle::DecayCursor;

const LOOSE: u64 = 900_000;
const BUILT: u64 = 900_100;

fn placed(w: &mut World, id: u64) -> Entity {
    let e = w.spawn_empty().id();
    w.resource_mut::<NetIndex>().0.insert(NetId(id), e);
    e
}

#[test]
fn a_replays_decay_cycle_goes_on_where_vanillas_stood() {
    let mut h = Harness::new();
    h.join(1, 7);
    let w = h.sim.world_mut();
    let loose: Vec<Entity> = (0..20).map(|i| placed(w, LOOSE + i)).collect();
    let built: Vec<Entity> = (0..20).map(|i| placed(w, BUILT + i)).collect();
    let mut m = w.get_resource_or_init::<BuildingManager>();
    *m = BuildingManager::default();
    m.buildings.insert(7, built[..3].to_vec());
    m.buildings.insert(9, built[3..].to_vec());
    loose.iter().for_each(|&e| m.loose.add(e));

    let now = w.resource::<crate::sim::SimTime>().seconds();
    let (tt, dt) = (now.to_bits(), 0.1f32.to_bits());
    // two ids ours does not have, and ours' first is not in vanilla's list: it takes the first one's slot
    let mut world = vec![3, 1];
    world.extend((1..20).rev().map(|i| u32::try_from(LOOSE + i).unwrap()));
    world.insert(3, 2);
    let id = |i: u64| u32::try_from(BUILT + i).unwrap();
    let mut building = vec![1, 2, 3, id(0), id(1), id(2), 17];
    building.extend((3..20).map(id));
    // the mark comes in the save's first frame, after its cycle
    let read = |state: &str, rts: &[u32]| json!({"tt": (now + 0.05).to_bits(), "state": state, "rts": rts});
    let ticks = json!({"clock_ticks": {
        "frames": [dt, dt, dt, dt, dt], "frame_runs": [[0, tt]], "save_rt": {"1": [{"tt": tt, "fi": 0}]},
        "real_read": {"0": [read("ServerBuildingManager.WorldDecayTick", &world), read("ServerBuildingManager.BuildingDecayTick", &building)]},
    }});
    w.insert_resource(super::pins::load(&ticks.to_string()));
    w.insert_resource(crate::persist::clocks::LoadedAt { time: now, ..Default::default() });
    w.remove_resource::<VanillaFrames>();
    w.remove_resource::<DecayCursor>();

    // five a frame, the one a frame stops at again in the next
    h.advance(Duration::from_millis(101));
    assert!(!h.sim.world().contains_resource::<DecayCursor>(), "the frame before the mark");
    h.advance(Duration::from_millis(100));
    let at = |h: &Harness| h.sim.world().resource::<DecayCursor>().at();
    assert_eq!(at(&h), [1, 6, 7], "one frame");
    h.advance(Duration::from_millis(200));
    assert_eq!(at(&h), [1, 14, 15], "three frames");
    let m = h.sim.world().resource::<BuildingManager>();
    let order: Vec<Option<Entity>> = (0..m.loose.len()).map(|i| m.loose.get(i)).collect();
    let some = |e: &Entity| Some(*e);
    let mut want: Vec<Option<Entity>> = loose[..1].iter().map(some).chain(loose[1..].iter().rev().map(some)).collect();
    want.insert(2, None);
    assert_eq!(order, want);
}
