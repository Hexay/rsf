//! An IO entity in the graph ([`Node`]) and its wire ends ([`Slot`]); re-exported by `graph`.

use crate::graph::{IoType, ON, QueueType};
use crate::kind::Kind;

/// `IOEntity.IOSlot`, the parts the server's logic reads.
#[derive(Debug, Clone, PartialEq)]
pub struct Slot {
    pub connected: Option<u64>,
    pub connected_to_slot: i32,
    pub ty: IoType,
    pub main_power_slot: bool,
    pub root_connections_only: bool,
    /// `handlePosition` (entity space; fluid gravity reads it).
    pub handle: [f32; 3],
}

impl Slot {
    /// port: IOEntity.IOSlot.Clear — line points/anchors are the host's (`io::save` drops them).
    pub fn clear(&mut self) {
        crate::trace::mark("IOEntity.IOSlot.Clear");
        self.clear_ref();
        self.connected_to_slot = 0;
    }

    /// port: IOEntity.IORef.Set
    pub fn set(&mut self, id: u64) {
        crate::trace::mark("IOEntity.IORef.Set");
        self.connected = Some(id);
    }

    /// port: IOEntity.IORef.Clear
    pub fn clear_ref(&mut self) {
        crate::trace::mark("IOEntity.IORef.Clear");
        self.connected = None;
    }
}

#[derive(Debug, Clone)]
pub struct Node {
    pub id: u64,
    /// Vanilla's runtime type name.
    pub ty: String,
    pub kind: Kind,
    pub flags: i32,
    pub destroyed: bool,
    pub io_type: IoType,
    pub source_item: bool,
    pub inputs: Vec<Slot>,
    pub outputs: Vec<Slot>,
    pub cached_outputs_used: i32,
    pub last_passthrough_energy: i32,
    pub last_energy: i32,
    pub current_energy: i32,
    pub changed_count: i32,
    pub last_change_time: f32,
    pub last_update_time: f32,
    pub last_update_blocked_frame: i32,
    pub ensure_outputs_updated: bool,
    /// `transform.position` / `rotation` (fluid gravity: `TransformPoint` of the handles).
    pub pos: [f32; 3],
    pub rot: [f32; 4],
}

impl Node {
    pub fn has(&self, f: i32) -> bool {
        self.flags & f == f
    }

    pub fn set(&mut self, f: i32, on: bool) {
        if on {
            self.flags |= f;
        } else {
            self.flags &= !f;
        }
    }

    /// `IsOn()`.
    pub fn is_on(&self) -> bool {
        self.has(ON)
    }

    /// port: IOEntity.get_HasBlockedUpdatedOutputsThisFrame — `frame` = `Time.frameCount`.
    pub fn has_blocked_updated_outputs_this_frame(&self, frame: i32) -> bool {
        frame == self.last_update_blocked_frame
    }

    /// port: IOEntity.GetQueueType
    pub fn queue_type(&self) -> QueueType {
        crate::trace::mark("IOEntity.GetQueueType");
        match self.io_type {
            IoType::Electric if self.source_item => QueueType::ElectricLowPriority,
            IoType::Electric => QueueType::ElectricHighPriority,
            IoType::Fluidic => QueueType::Fluidic,
            IoType::Kinetic => QueueType::Kinetic,
            IoType::Generic => QueueType::Generic,
            IoType::Industrial => QueueType::Industrial,
        }
    }
}
