use std::time::Duration;

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, LootContainer as ProtoLootContainer};
use rsf_server::determinism::start::StartFrame;
use rsf_server::entity::save::SaveInfo;
use rsf_server::entity::{NetId, Networkable};
use rsf_server::item::ItemContainer;
use rsf_server::item::container::Accept;
use rsf_server::loot::{LootInventory, refresh};
use rsf_server::sim::SimTime;
use rsf_server::truth::loot::{LootTable, LootTables};

const PREFAB: u32 = 77;
const DT: f64 = 0.03125;

/// `SimTime` far from 0, so its f32 seconds round coarser than lockstep's `Time.time`.
fn world(lockstep: bool) -> World {
    let mut w = World::new();
    w.insert_resource(SimTime { now: Duration::from_secs_f64(1_000_000.1), frame: 50, delta: DT as f32, ..Default::default() });
    if lockstep {
        w.insert_resource(StartFrame { frame: 10, dt: DT });
    }
    let table = LootTable { min_refresh: 600.0, max_refresh: 1200.0, ..Default::default() };
    w.insert_resource(LootTables([(PREFAB, table)].into_iter().collect()));
    w
}

fn container(w: &mut World, left: f32) -> Entity {
    let net = Networkable { id: NetId(5), prefab_id: PREFAB, group: None, creation_frame: 0 };
    let e = w.spawn((net, LootInventory(ItemContainer::server_initialize(1, 4, 0, 0, Accept::Any)))).id();
    let lc = ProtoLootContainer { countdown_time_remaining: left, ..Default::default() };
    refresh::load(w, e, &ProtoEntity { loot_container: Some(Box::new(lc)), ..Default::default() });
    e
}

fn advance(w: &mut World, frames: u64) {
    let mut t = w.resource_mut::<SimTime>();
    t.now += Duration::from_secs_f64(frames as f64 * DT);
    t.frame += frames;
}

fn saved_left(w: &World, e: Entity) -> f32 {
    let t = *w.resource::<SimTime>();
    let mut msg = ProtoEntity::default();
    refresh::save(w, e, SaveInfo::disk(t.seconds(), t.frame), &mut msg);
    msg.loot_container.unwrap().countdown_time_remaining
}

/// `LootContainer.Save`: `currentLootCountdownLength - (cachedTime.Time - timeAtLootCountdownStarted)`,
/// both stamps on lockstep's `Time.time`, not `SimTime` from boot.
#[test]
fn lockstep_save_reads_time_time() {
    let mut w = world(true);
    let e = container(&mut w, 700.3);
    advance(&mut w, 7);
    let (t0, t1) = ((40.0 * DT) as f32, (47.0 * DT) as f32);
    assert_eq!(saved_left(&w, e), 700.3 - (t1 - t0));
}

/// Off lockstep `Time.time` is `SimTime`'s.
#[test]
fn free_clock_save_reads_sim_time() {
    let mut w = world(false);
    let t0 = w.resource::<SimTime>().seconds();
    let e = container(&mut w, 700.3);
    advance(&mut w, 7);
    let t1 = w.resource::<SimTime>().seconds();
    assert_eq!(saved_left(&w, e), 700.3 - (t1 - t0));
}

/// A recorded `SaveInfo` of another frame keeps its own time off lockstep, and maps its frame on it.
#[test]
fn game_time_of_another_frame() {
    let w = world(false);
    assert_eq!(SaveInfo::disk(12.5, 3).game_time(&w), 12.5);
    let w = world(true);
    assert_eq!(SaveInfo::disk(12.5, 26).game_time(&w), (16.0 * DT) as f32);
}
