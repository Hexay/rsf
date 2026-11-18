//! The IO world: entities by net id, vanilla's static process queues, invokes, clocks, convars.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use rsf_vectors::Trace;

use crate::kind::Kind;
use crate::rng::UnityRandom;

pub const ON: i32 = 0x2;
pub const OPEN: i32 = 0x8;
pub const ON_FIRE: i32 = 0x4;
pub const BUSY: i32 = 0x2000;
pub const RESERVED1: i32 = 0x80;
pub const RESERVED2: i32 = 0x100;
pub const RESERVED3: i32 = 0x200;
pub const RESERVED4: i32 = 0x400;
pub const RESERVED5: i32 = 0x800;
pub const RESERVED6: i32 = 0x4000;
pub const RESERVED7: i32 = 0x8000;
/// `IOEntity.Flag_HasPower`.
pub const RESERVED8: i32 = 0x10000;
pub const RESERVED9: i32 = 0x20000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IoType {
    Electric = 0,
    Fluidic = 1,
    Kinetic = 2,
    Generic = 3,
    Industrial = 4,
}

impl IoType {
    pub fn from_i64(v: i64) -> Option<Self> {
        Some(match v {
            0 => Self::Electric,
            1 => Self::Fluidic,
            2 => Self::Kinetic,
            3 => Self::Generic,
            4 => Self::Industrial,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueueType {
    ElectricLowPriority = 0,
    ElectricHighPriority = 1,
    Fluidic = 2,
    Kinetic = 3,
    Generic = 4,
    Industrial = 5,
}

/// `IOEntity._processQueues` iteration order (its dictionary's insertion order).
pub const QUEUE_ORDER: [QueueType; 6] = [
    QueueType::ElectricHighPriority,
    QueueType::ElectricLowPriority,
    QueueType::Fluidic,
    QueueType::Kinetic,
    QueueType::Generic,
    QueueType::Industrial,
];

impl QueueType {
    pub fn name(self) -> &'static str {
        match self {
            Self::ElectricLowPriority => "ElectricLowPriority",
            Self::ElectricHighPriority => "ElectricHighPriority",
            Self::Fluidic => "Fluidic",
            Self::Kinetic => "Kinetic",
            Self::Generic => "Generic",
            Self::Industrial => "Industrial",
        }
    }

    pub fn from_i64(v: i64) -> Option<Self> {
        QUEUE_ORDER.into_iter().find(|q| *q as i64 == v)
    }
}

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
    /// `IOSlot.Clear()`.
    pub fn clear(&mut self) {
        self.connected = None;
        self.connected_to_slot = 0;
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

    /// `IOEntity.GetQueueType()`.
    pub fn queue_type(&self) -> QueueType {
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

#[derive(Debug, Clone, Copy)]
pub struct Convars {
    /// `IOEntity.responsetime`.
    pub responsetime: f32,
    /// `IOEntity.backtracking`.
    pub backtracking: i32,
    /// `IOEntity.infiniteIoPower`.
    pub infinite_power: bool,
    /// `powergrid.enabled` (and a PowergridManager present).
    pub powergrid: bool,
    /// `IOEntity.frameBudget*Ms`, by `QueueType`.
    pub budgets: [f32; 6],
    /// `server.waterContainersLeaveWaterBehind`.
    pub water_leave_behind: bool,
}

impl Default for Convars {
    fn default() -> Self {
        Self { responsetime: 0.1, backtracking: 8, infinite_power: false, powergrid: false, budgets: [0.5, 1.0, 0.25, 1.0, 1.0, 0.25], water_leave_behind: false }
    }
}

/// Unity's clocks at the call: `realtimeSinceStartup`, `Time.time`, `Time.frameCount`.
#[derive(Debug, Clone, Copy, Default)]
pub struct Clock {
    pub realtime: f32,
    pub time: f32,
    pub frame: i32,
    /// `Time.deltaTime`.
    pub delta: f32,
}

/// A network send vanilla makes for an entity; the host turns these into messages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Send {
    /// `SendNetworkUpdate_Flags`: an EntityFlags message now.
    Flags,
    /// `SendNetworkUpdate`: a full update with the next batch.
    Update,
    /// `SendNetworkUpdateImmediate`.
    Immediate,
}

/// Static state outside the IO graph that IO classes read or write.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct World {
    /// `OilSwitchBroadcast.activeSwitches` (a List: insertion order).
    pub oil_active: Vec<u64>,
    /// `RFManager._broadcasters` by frequency.
    pub rf_broadcasters: BTreeMap<i32, BTreeSet<u64>>,
    /// `RFManager._listeners` by frequency (only their presence is modelled: see rf.rs).
    pub rf_listeners: BTreeMap<i32, BTreeSet<u64>>,
    /// `RFManager._isFrequencyBroadcasting`.
    pub rf_broadcasting: BTreeMap<i32, bool>,
    /// `PowergridManager.Server_GetCurrentPowerlineEnergy()`.
    pub powerline_energy: i32,
    /// `WaterCatcher.OilProductionStartDelay`.
    pub oil_production_start_delay: f32,
    /// `AutoTurret.GlobalPowerCounter`.
    pub turret_power_counter: i32,
    /// ComputerStationIO nodes whose parent station is On (`parentComputer.IsOn()`; the host's).
    pub stations_on: BTreeSet<u64>,
    /// `WaterCatcher.ForceEnableConditionalSpawning`.
    pub force_enable_conditional_spawning: bool,
}

#[derive(Debug, Default)]
pub struct Io {
    pub nodes: BTreeMap<u64, Node>,
    /// By `QueueType as usize`; members may be entities outside `nodes`.
    pub queues: [VecDeque<u64>; 6],
    pub clock: Clock,
    pub conv: Convars,
    pub rng: UnityRandom,
    pub invokes: crate::invoke::Invokes,
    pub world: World,
    /// Sends since the host last drained them, in call order.
    pub sends: Vec<(u64, Send)>,
    /// The IO classes' `PersistentObjectWorkQueue`s.
    pub work: crate::workq::Queues,
    /// `DoorManipulator.DoActionDoorMissing` calls: `FindDoor` is a physics query, the host's.
    pub find_door: Vec<u64>,
    /// `FindDoor`'s answers in call order when known up front (the vector harness's recorded ones).
    pub door_finds: Option<std::collections::VecDeque<Option<u64>>>,
    /// Due invokes whose action is the host's (inventory), by vanilla `Type.Method`.
    pub host_invokes: Vec<(u64, &'static str)>,
    /// `Effect.server.Run` calls, by the prefab field that names the effect (the host's).
    pub effects: Vec<(u64, &'static str)>,
    /// NeonSign frame changes in call order: (id, frame, `ClientRPC(SetFrame, frame)` sent).
    pub neon_frames: Vec<(u64, i32, bool)>,
    /// Speaker links and their `ClientRPC`s (`audio`).
    pub audio: crate::audio::Audio,
    /// The host's random stream while lent (`Io::range_int`).
    pub draws: Option<crate::env::HostDraws>,
    /// Records probed calls when checking vectors.
    pub trace: Option<Trace>,
    pub probe: Option<Box<dyn crate::trace::Sink>>,
    pub hooks: Option<Box<dyn crate::env::HostHooks>>,
}

impl Io {
    pub fn n(&self, id: u64) -> &Node {
        &self.nodes[&id]
    }

    pub fn m(&mut self, id: u64) -> &mut Node {
        self.nodes.get_mut(&id).unwrap_or_else(|| panic!("io node {id} missing"))
    }

    /// `slot.connectedTo.Get()`: the entity, while it exists.
    pub fn connected(&self, id: u64, slot: usize, input: bool) -> Option<u64> {
        let n = self.n(id);
        let s = if input { n.inputs.get(slot) } else { n.outputs.get(slot) }?;
        // EntityRef.Get: null for a destroyed entity (IsValid)
        s.connected.filter(|c| self.nodes.get(c).is_some_and(|n| !n.destroyed))
    }

    pub fn enqueue(&mut self, id: u64) {
        let q = self.n(id).queue_type();
        self.queues[q as usize].push_back(id);
    }

    pub fn send(&mut self, id: u64, s: Send) { self.sends.push((id, s)); }

    /// `using (StartSetFlags(mode))`: `mode`'s send on dispose when the flags changed (`None` = Local).
    pub fn flags_scope<R>(&mut self, id: u64, mode: Option<Send>, f: impl FnOnce(&mut Io) -> R) -> R {
        let before = self.n(id).flags;
        let r = f(self);
        if self.nodes.get(&id).is_some_and(|n| n.flags != before) {
            if let Some(s) = mode {
                self.send(id, s);
            }
            crate::virt::on_flags_changed(self, id, before);
        }
        r
    }

    /// `SetFlag(f, on)` (FlagsUpdateMode.SendNetworkUpdate).
    pub fn set_flag(&mut self, id: u64, f: i32, on: bool) {
        self.flags_scope(id, Some(Send::Update), |io| io.m(id).set(f, on));
    }
}
