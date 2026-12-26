//! `Save` of the research and mixing tables: their state is the record's.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, MixingTable as ProtoMixing, ResearchTable as ProtoResearch};

use crate::deployable::ctx;
use crate::deployable::small::saves_port::{MixingTable, mixing_load, mixing_save, research_save};
use crate::entity::save::SaveInfo;
use crate::entity::saved::Restored;
use crate::persist::clocks::LoadedAt;
use crate::sim::SimTime;

pub fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    if ctx::is(world, e, "ResearchTable") {
        research(world, e, info, msg);
    } else if ctx::is(world, e, "MixingTable") {
        mixing(world, info, msg);
    }
}

fn loaded_real(world: &World) -> f32 {
    world.get_resource::<LoadedAt>().map_or(0.0, |a| a.real)
}

/// The record's time left counts from the load (`ResearchTable.Load`); one without it never researched
/// (`researchFinishedTime` 0).
fn research(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    let at = loaded_real(world);
    let left = msg.research_table.as_deref().map_or(-at, |r| r.research_time_left);
    // `persist::clocks::advance` moves a record's on for the disk
    let advanced = info.for_disk && world.contains_resource::<LoadedAt>() && world.get::<Restored>(e).is_some();
    let saved = if advanced { ProtoResearch { research_time_left: left } } else { research_save(at + left, info.real_time(world)) };
    msg.research_table = Some(Box::new(saved));
}

/// `researchFinishedTime = realtimeSinceStartup + after`; `None` = 0 (`EndResearch`).
pub fn set_research_finish(world: &mut World, e: Entity, after: Option<f32>) {
    let t = world.resource::<SimTime>();
    let now = SaveInfo::disk(t.seconds(), t.frame).real_time(world);
    let finished = after.map_or(0.0, |a| now + a);
    let left = finished - loaded_real(world);
    if let Some(mut r) = world.get_mut::<Restored>(e) {
        r.0.research_table = Some(Box::new(ProtoResearch { research_time_left: left }));
    }
}

/// No mixing runs here (`bench::mixing_switch`): no recipe, and no tick since the start (`lastTickTimestamp` 0).
fn mixing(world: &World, info: SaveInfo, msg: &mut ProtoEntity) {
    let mut m = MixingTable::default();
    mixing_load(&mut m, msg.mixing_table.as_deref());
    msg.mixing_table = Some(Box::new(mixing_save(&m, info.for_disk, info.real_time(world), None)));
}

/// `StopMixing`: `RemainingMixTime = 0`.
pub fn stop_mixing(world: &mut World, e: Entity) {
    if let Some(mut r) = world.get_mut::<Restored>(e) {
        let m: &mut ProtoMixing = r.0.mixing_table.get_or_insert_default();
        m.remaining_mix_time = 0.0;
    }
}
