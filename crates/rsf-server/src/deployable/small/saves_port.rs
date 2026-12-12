//! Save/Load and small state of `ZiplineLaunchPoint`, `ZiplineArrivalPoint`, `RockingChair`,
//! `MixingTable` (their .cs Save/Load/ServerInit). Live mixing-table RPCs are
//! `deployable::farm::bench`. Breadth pass: unwired.

use rsf_physics::{Quat, Vec3, v3};
use rsf_proto::generated::protobuf::{
    MixingTable as ProtoMixingTable, RockingChair as ProtoRockingChair, VectorData, Zipline, ZiplineArrivalPoint as ProtoArrival,
};
use rsf_proto::generated::unityengine::Vector3 as PVector3;

use crate::math::unity::{angle_axis, euler, euler_angles, mul};

fn vd(v: Vec3) -> VectorData {
    VectorData { x: v.x, y: v.y, z: v.z }
}

fn from_vd(v: &VectorData) -> Vec3 {
    v3(v.x, v.y, v.z)
}

/// port: ZiplineLaunchPoint.Save — the `zipline` message's destinations (created when absent).
#[crate::probe::hit]
pub fn zipline_launch_save(msg: &mut Option<Box<Zipline>>, targets: &[Vec3]) {
    msg.get_or_insert_with(Default::default).destination_points = targets.iter().copied().map(vd).collect();
}

/// port: ZiplineLaunchPoint.Load
#[crate::probe::hit]
pub fn zipline_launch_load(targets: &mut Vec<Vec3>, msg: Option<&Zipline>) {
    if let Some(m) = msg {
        *targets = m.destination_points.iter().map(from_vd).collect();
    }
}

/// port: ZiplineArrivalPoint.Save — `linePositions` (null throws in vanilla: TODO(exact), empty here).
#[crate::probe::hit]
pub fn zipline_arrival_save(msg: &mut Option<Box<ProtoArrival>>, line_positions: Option<&[Vec3]>) {
    msg.get_or_insert_with(Default::default).line_points = line_positions.unwrap_or_default().iter().copied().map(vd).collect();
}

/// port: ZiplineArrivalPoint.Load — only while no line is set.
#[crate::probe::hit]
pub fn zipline_arrival_load(line_positions: &mut Option<Vec<Vec3>>, msg: Option<&ProtoArrival>) {
    if let Some(m) = msg
        && line_positions.is_none()
    {
        *line_positions = Some(m.line_points.iter().map(from_vd).collect());
    }
}

/// `RockingChair`'s rest pose.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RockingChair {
    pub max_rocking_angle: f32,
    pub init_local_rot: Vec3,
    pub init_local_y: f32,
    pub max: Quat,
    pub min: Quat,
}

/// port: RockingChair.SaveBaseLocalPos — `local_rot`/`local_y` = the transform's local pose.
#[crate::probe::hit]
pub fn rocking_save_base_local_pos(c: &mut RockingChair, local_rot: Quat, local_y: f32) {
    c.init_local_rot = euler_angles(local_rot);
    c.init_local_y = local_y;
    let base = euler(c.init_local_rot);
    let right = v3(1.0, 0.0, 0.0);
    c.max = mul(base, angle_axis(c.max_rocking_angle, right));
    c.min = mul(base, angle_axis(0.0 - c.max_rocking_angle, right));
}

/// port: RockingChair.ResetChair — the local rotation and local y to restore.
#[crate::probe::hit]
pub fn rocking_reset_chair(c: &RockingChair) -> (Quat, f32) {
    (euler(c.init_local_rot), c.init_local_y)
}

/// port: RockingChair.ServerInit — after the base's.
#[crate::probe::hit]
pub fn rocking_server_init(c: &mut RockingChair, local_rot: Quat, local_y: f32) -> (Quat, f32) {
    rocking_save_base_local_pos(c, local_rot, local_y);
    rocking_reset_chair(c)
}

/// port: RockingChair.Save
#[crate::probe::hit]
pub fn rocking_save(c: &RockingChair) -> ProtoRockingChair {
    let r = c.init_local_rot;
    ProtoRockingChair { init_euler: PVector3 { x: r.x, y: r.y, z: r.z }, init_y: c.init_local_y }
}

/// port: RockingChair.Load — server only; a saved y of 0 keeps the transform's (`local_y`). Returns
/// the local rotation to apply.
#[crate::probe::hit]
pub fn rocking_load(c: &mut RockingChair, msg: Option<&ProtoRockingChair>, local_y: f32) -> Option<Quat> {
    let m = msg?;
    c.init_local_rot = v3(m.init_euler.x, m.init_euler.y, m.init_euler.z);
    c.init_local_y = if m.init_y == 0.0 { local_y } else { m.init_y };
    Some(euler(c.init_local_rot))
}

/// `MixingTable`'s mix state.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct MixingTable {
    pub remaining_mix_time: f32,
    pub total_mix_time: f32,
    pub cooking_item_id: i32,
    pub pending_item_id: i32,
    pub last_tick_timestamp: f32,
}

/// port: MixingTable.get_TotalMixTime
#[crate::probe::hit]
pub fn total_mix_time(m: &MixingTable) -> f32 {
    m.total_mix_time
}

/// port: MixingTable.get_RemainingMixTime
#[crate::probe::hit]
pub fn remaining_mix_time(m: &MixingTable) -> f32 {
    m.remaining_mix_time
}

/// port: MixingTable.Save — off disk the remaining time is net of the time since the last tick
/// (`realtime` = `cachedTime.RealTimeSinceStartup`) and the recipe's product id (-1 none).
#[crate::probe::hit]
pub fn mixing_save(m: &MixingTable, for_disk: bool, realtime: f32, current_recipe_item: Option<i32>) -> ProtoMixingTable {
    let mut p = ProtoMixingTable { pending_item: m.pending_item_id, total_mix_time: m.total_mix_time, ..Default::default() };
    if for_disk {
        p.remaining_mix_time = m.remaining_mix_time;
    } else {
        p.remaining_mix_time = m.remaining_mix_time - (realtime - m.last_tick_timestamp).max(0.0);
        p.current_recipe = current_recipe_item.unwrap_or(-1);
    }
    p
}

/// port: MixingTable.Load
#[crate::probe::hit]
pub fn mixing_load(m: &mut MixingTable, msg: Option<&ProtoMixingTable>) {
    if let Some(p) = msg {
        m.remaining_mix_time = p.remaining_mix_time;
        m.total_mix_time = p.total_mix_time;
        m.cooking_item_id = p.current_recipe;
        m.pending_item_id = p.pending_item;
    }
}

/// port: MixingTable.ServerInit — after the base's the inventory gets `CanAcceptItem` (combined)
/// and `OnItemAddedOrRemoved`, and the recipes are cached: all the caller's (container delegates).
#[crate::probe::hit]
pub fn mixing_server_init() {}

/// port: ResearchTable.ResetState — after the base's.
#[crate::probe::hit]
pub fn research_reset_state(research_finished_time: &mut f32) {
    *research_finished_time = 0.0;
}

/// port: ResearchTable.ServerInit — the inventory's `canAcceptItem = ItemFilter` (the caller's).
#[crate::probe::hit]
pub fn research_server_init() {}

/// What `ResearchTable.PostServerLoad` does after the base's.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ResearchPostLoad {
    /// `Invoke(ResearchAttemptFinished, researchDuration)` while On.
    pub finish_in: Option<f32>,
    /// `inventory.SetLocked(false)`, always.
    pub unlock_inventory: bool,
}

/// port: ResearchTable.PostServerLoad
#[crate::probe::hit]
pub fn research_post_server_load(on: bool, research_duration: f32) -> ResearchPostLoad {
    ResearchPostLoad { finish_in: on.then_some(research_duration), unlock_inventory: true }
}

/// port: ResearchTable.Save — the time left on `cachedTime`'s realtime.
#[crate::probe::hit]
pub fn research_save(research_finished_time: f32, cached_realtime: f32) -> rsf_proto::generated::protobuf::ResearchTable {
    rsf_proto::generated::protobuf::ResearchTable { research_time_left: research_finished_time - cached_realtime }
}

/// port: ResearchTable.Load — the finish time from now (`realtimeSinceStartup`).
#[crate::probe::hit]
pub fn research_load(research_finished_time: &mut f32, msg: Option<&rsf_proto::generated::protobuf::ResearchTable>, realtime: f32) {
    if let Some(m) = msg {
        *research_finished_time = realtime + m.research_time_left;
    }
}
