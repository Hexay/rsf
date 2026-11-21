//! `Load(LoadInfo)` overrides of the graph's classes, over the `ioEntity` message fields
//! ([`IoMsg`]); each runs after its base (BaseEntity.Load, the host's, sets the flags first).
//! Inventories, controllers and wire geometry are the host's ([`Env`]).

use crate::env::Env;
use crate::graph::{BUSY, IoType, Io, RESERVED8, Send, Slot};
use crate::kind::Kind;
use crate::trace::traced;

/// `IOEntity.IOConnection` as the graph reads it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IoConn {
    pub connected_id: u64,
    pub connected_to_slot: i32,
    pub ty: i32,
    /// `linePointList` holds at least one point.
    pub has_line_points: bool,
}

/// `info.msg.ioEntity` (`None` fields: absent lists).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct IoMsg {
    pub inputs: Option<Vec<IoConn>>,
    pub outputs: Option<Vec<IoConn>>,
    pub generic_int1: i32,
    pub generic_float1: f32,
    pub generic_float2: f32,
    pub generic_ent_ref1: u64,
}

fn blank_slot() -> Slot {
    Slot { connected: None, connected_to_slot: 0, ty: IoType::Electric, main_power_slot: false, root_connections_only: false, handle: [0.0; 3] }
}

fn apply(s: &mut Slot, c: &IoConn) {
    s.connected = (c.connected_id != 0).then_some(c.connected_id);
    s.connected_to_slot = c.connected_to_slot;
    s.ty = IoType::from_i64(c.ty.into()).unwrap_or(s.ty);
}

/// port: IOEntity.Load — the inputs from a network message only; outputs resized to the saved
/// count, one without line points or a valid target cleared, then re-pointed. Names, colours,
/// line points and anchors are the host's; then `RefreshIndustrialPreventBuilding` (host).
pub fn io_entity_load(io: &mut Io, env: &mut dyn Env, id: u64, msg: Option<&IoMsg>, from_disk: bool) {
    traced(io, "IOEntity.Load", Some(id), Vec::new, |io| {
        let Some(m) = msg else { return };
        if let (false, Some(ins)) = (from_disk, &m.inputs) {
            let n = io.m(id);
            n.inputs.resize(ins.len(), blank_slot());
            for (s, c) in n.inputs.iter_mut().zip(ins) {
                apply(s, c);
            }
        }
        if let Some(outs) = &m.outputs {
            let n = io.m(id);
            if n.outputs.len() != outs.len() && !outs.is_empty() {
                n.outputs.resize(outs.len(), blank_slot());
            }
            for (s, c) in n.outputs.iter_mut().zip(outs) {
                if !c.has_line_points || c.connected_id == 0 {
                    s.clear();
                }
                apply(s, c);
            }
        }
        crate::entities::refresh_industrial_prevent_building(io, env, id);
    })
}

/// port: TimerSwitch.Load
pub fn timer_load(io: &mut Io, id: u64, msg: Option<&IoMsg>) {
    crate::trace::mark("TimerSwitch.Load");
    if let (Some(m), Kind::Timer(t)) = (msg, &mut io.m(id).kind) {
        (t.time_passed, t.timer_length) = (m.generic_float1, m.generic_float2);
    }
}

/// port: PressButton.Load
pub fn press_load(io: &mut Io, id: u64, msg: Option<&IoMsg>) {
    crate::trace::mark("PressButton.Load");
    if let (Some(m), Kind::PressButton(p)) = (msg, &mut io.m(id).kind) {
        p.press_duration = m.generic_float1;
    }
}

/// port: RFBroadcaster.Load
pub fn rf_broadcaster_load(io: &mut Io, id: u64, msg: Option<&IoMsg>) {
    crate::trace::mark("RFBroadcaster.Load");
    if let (Some(m), Kind::RfBroadcaster { frequency }) = (msg, &mut io.m(id).kind) {
        *frequency = m.generic_int1;
    }
}

/// port: DoorManipulator.Load — the ref's uid only (SetupInitialDoorConnection resolves it).
pub fn door_manipulator_load(io: &mut Io, id: u64, msg: Option<&IoMsg>) {
    crate::trace::mark("DoorManipulator.Load");
    if let (Some(m), Kind::DoorManipulator(d)) = (msg, &mut io.m(id).kind) {
        (d.entity_ref, d.power_action) = (m.generic_ent_ref1, m.generic_int1);
    }
}

/// port: CardReader.Load — `(accessLevel, accessDuration)`, kept by the host.
pub fn card_reader_load(msg: Option<&IoMsg>) -> Option<(i32, f32)> {
    crate::trace::mark("CardReader.Load");
    msg.map(|m| (m.generic_int1, m.generic_float1))
}

/// port: SlidingProgressDoor.Load — reads `sphereEntity` and keeps nothing.
pub fn sliding_progress_door_load() {}

/// port: ElectricGenerator.Load — from disk: the PuzzleReset's own Load (host), then the saved
/// `requiredPowergridStage`; a generator that newly needs a stage joins the powergrid.
pub fn generator_load(io: &mut Io, env: &mut dyn Env, id: u64, from_disk: bool, has_puzzle_reset: bool, required_stage: Option<i32>) {
    traced(io, "ElectricGenerator.Load", Some(id), Vec::new, |io| {
        if !from_disk {
            return;
        }
        if has_puzzle_reset {
            env.puzzle_reset_load(id);
        }
        let Some(stage) = required_stage else { return };
        let Kind::Generator(g) = &mut io.m(id).kind else { return };
        let had = g.required_powergrid_stage > 0;
        g.required_powergrid_stage = stage;
        if stage > 0 && !had {
            env.powergrid_add_entity(id);
        }
    })
}

/// port: ContainerIOEntity.Load — from disk: `storageBox.contents` into the inventory.
pub fn container_load(env: &mut dyn Env, id: u64, from_disk: bool, has_storage_box: bool) {
    if from_disk && has_storage_box {
        env.inventory_load(id);
    }
}

/// port: ItemBasedFlowRestrictor.Load — `storageBox.contents` into the inventory (disk or not).
pub fn restrictor_load(env: &mut dyn Env, id: u64, has_storage_box: bool) {
    if has_storage_box {
        env.inventory_load(id);
    }
}

/// DeployableBoomBox.Load's first step, before the base's: `BoxController.Load(info)`.
pub fn boombox_load_controller(env: &mut dyn Env, id: u64) {
    env.boombox_controller(id, crate::host::BoomBoxCall::Load);
}

/// port: DeployableBoomBox.Load — after [`boombox_load_controller`] and the base: a static box
/// is powered (Reserved8).
pub fn boombox_load(io: &mut Io, id: u64, is_static: bool) {
    traced(io, "DeployableBoomBox.Load", Some(id), Vec::new, |io| {
        if is_static {
            io.flags_scope(id, Some(Send::Update), |io| io.m(id).set(RESERVED8, true));
        }
    })
}

/// port: Telephone.Load — the controller's fields (host); from disk the phone is idle (Busy off).
pub fn telephone_load(io: &mut Io, env: &mut dyn Env, id: u64, has_telephone: bool, from_disk: bool) {
    traced(io, "Telephone.Load", Some(id), Vec::new, |io| {
        if !has_telephone {
            return;
        }
        env.phone_load(id, from_disk);
        if from_disk {
            io.flags_scope(id, Some(Send::Update), |io| io.m(id).set(BUSY, false));
        }
    })
}
