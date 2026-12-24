//! A copy of `Agent`'s private `RustNavMeshAgent` fields, for the emit bind's brain-part reads and
//! the vector bench's writes (rsf-server animal/brain/vector_fields.rs); vanilla names in the field docs.

use super::{Agent, V3};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AgentView {
    /// `previousPositionNS`.
    pub prev: V3,
    /// `_acceleration.currentValue`.
    pub acceleration: f32,
    /// `deceleration.currentValue`.
    pub deceleration: f32,
    /// `_autoBraking`.
    pub auto_braking: bool,
    /// `remainingCornerTailDistance`.
    pub tail: f32,
    /// `lastCornerIsEnd`.
    pub last_is_end: bool,
    /// `cornersDirty`.
    pub dirty: bool,
    /// `lastCornerPullPositionNS`.
    pub last_pull: V3,
    /// `lastCornerPullTime`.
    pub last_pull_time: f32,
    /// `lastSeenTileVersion`.
    pub seen_tiles: i32,
    /// `anchorCheckedTileDataVersion`.
    pub anchor_data: i32,
    /// `lastCheckedFlagStamp`.
    pub stamp: u32,
    /// `lastCheckedNpcDoors`.
    pub last_npc_doors: bool,
    /// `pendingOptimizeTargetNS` when `hasPendingOptimize`.
    pub pending_optimize: Option<V3>,
    /// `_stoppingDistanceOverride`.
    pub stopping_override: f32,
    /// `lastFullPlanTime`.
    pub last_full_plan: f32,
    /// `currentDeviation`.
    pub deviation: f32,
    /// `cachedSteeringForwardNS` when `hasCachedSteeringForward`.
    pub cached_forward: Option<V3>,
    /// `_isStopped`.
    pub stopped: bool,
}

impl Agent {
    pub fn view(&self) -> AgentView {
        AgentView {
            prev: self.prev,
            acceleration: self.acceleration,
            deceleration: self.deceleration,
            auto_braking: self.auto_braking,
            tail: self.tail,
            last_is_end: self.last_is_end,
            dirty: self.dirty,
            last_pull: self.last_pull,
            last_pull_time: self.last_pull_time,
            seen_tiles: self.seen_tiles,
            anchor_data: self.anchor_data,
            stamp: self.stamp,
            last_npc_doors: self.last_npc_doors,
            pending_optimize: self.pending_optimize,
            stopping_override: self.stopping_override,
            last_full_plan: self.last_full_plan,
            deviation: self.deviation,
            cached_forward: self.cached_forward,
            stopped: self.stopped,
        }
    }

    /// The vector bench's pre state: what [`Self::view`] gave, changed.
    pub fn set_view(&mut self, v: AgentView) {
        let AgentView { prev, acceleration, deceleration, auto_braking, tail, last_is_end, dirty, last_pull, last_pull_time, .. } = v;
        let AgentView { seen_tiles, anchor_data, stamp, last_npc_doors, pending_optimize, stopping_override, last_full_plan, .. } = v;
        (self.prev, self.acceleration, self.deceleration, self.auto_braking) = (prev, acceleration, deceleration, auto_braking);
        (self.tail, self.last_is_end, self.dirty, self.last_pull, self.last_pull_time) = (tail, last_is_end, dirty, last_pull, last_pull_time);
        (self.seen_tiles, self.anchor_data, self.stamp, self.last_npc_doors) = (seen_tiles, anchor_data, stamp, last_npc_doors);
        (self.pending_optimize, self.stopping_override, self.last_full_plan) = (pending_optimize, stopping_override, last_full_plan);
        (self.deviation, self.cached_forward, self.stopped) = (v.deviation, v.cached_forward, v.stopped);
    }
}
