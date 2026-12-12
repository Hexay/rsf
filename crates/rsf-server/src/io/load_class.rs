//! A restored node's `IOEntity.Load(fromDisk)` and its class's `Load` override, on the graph
//! (rsf-io's `loads` ports where they exist). The slots' names, colours and line points stay on
//! `IoProto` (`spawn::load_proto`).

use rsf_io::device::Device;
use rsf_io::env::Env;
use rsf_io::graph::Io;
use rsf_io::kind::Kind;
use rsf_io::loads::{self, IoConn, IoMsg};
use rsf_proto::generated::protobuf::{IOEntity as ProtoIo, IOEntityIOConnection as ProtoSlot};

fn conn(c: &ProtoSlot) -> IoConn {
    IoConn { connected_id: c.connected_id.0, connected_to_slot: c.connected_to_slot, ty: c.r#type, has_line_points: !c.line_point_list.is_empty() }
}

/// `info.msg.ioEntity` as rsf-io reads it.
pub fn io_msg(saved: &ProtoIo) -> IoMsg {
    IoMsg {
        inputs: Some(saved.inputs.iter().map(conn).collect()),
        outputs: Some(saved.outputs.iter().map(conn).collect()),
        generic_int1: saved.generic_int1,
        generic_float1: saved.generic_float1,
        generic_float2: saved.generic_float2,
        generic_ent_ref1: saved.generic_ent_ref1.0,
    }
}

/// What a restored node's Load reads beyond `ioEntity`.
pub struct Extra {
    pub generic_int3: i32,
    /// `electricGenerator.requiredPowergridStage`.
    pub generator_stage: Option<i32>,
}

/// The base's Load, then the class's (vanilla: `base.Load(info)` first in each override).
pub fn load(io: &mut Io, env: &mut dyn Env, id: u64, m: &IoMsg, x: &Extra) {
    loads::io_entity_load(io, env, id, Some(m), true);
    match &io.n(id).kind {
        Kind::Battery(_) => battery_load(io, id, m),
        Kind::Timer(_) => loads::timer_load(io, id, Some(m)),
        Kind::Branch { .. } => branch_load(io, id, m),
        Kind::RfBroadcaster { .. } => loads::rf_broadcaster_load(io, id, Some(m)),
        Kind::RfReceiver { .. } => rf_receiver_load(io, id, m),
        Kind::PressButton(_) => loads::press_load(io, id, Some(m)),
        Kind::DoorManipulator(_) => loads::door_manipulator_load(io, id, Some(m)),
        Kind::Hbhf(_) => hbhf_load(io, id, m),
        Kind::Device(Device::Seismic(_)) => seismic_load(io, id, m),
        Kind::Counter(_) => power_counter_load(io, id, m, x.generic_int3),
        Kind::CustomDoor(_) => custom_door_load(io, id, m),
        Kind::Liquid(l) if l.catcher.is_some() => {
            if let Kind::Liquid(l) = &mut io.m(id).kind
                && let Some(c) = l.catcher.as_mut()
            {
                rsf_io::catcher::load(c, m.generic_float1, true);
            }
        }
        // the PuzzleReset's own Load is persist::disk's; grid_queue::on_spawned joins the powergrid
        Kind::Generator(_) => loads::generator_load(io, env, id, true, false, x.generator_stage),
        _ => {}
    }
}

/// port: ElectricBattery.Load
#[crate::probe::hit]
fn battery_load(io: &mut Io, id: u64, m: &IoMsg) {
    if let Kind::Battery(b) = &mut io.m(id).kind {
        b.rust_watt_seconds = m.generic_float1;
    }
}

/// port: ElectricalBranch.Load
#[crate::probe::hit]
fn branch_load(io: &mut Io, id: u64, m: &IoMsg) {
    if let Kind::Branch { branch_amount } = &mut io.m(id).kind {
        *branch_amount = m.generic_int1;
    }
}

/// port: RFReceiver.Load
#[crate::probe::hit]
fn rf_receiver_load(io: &mut Io, id: u64, m: &IoMsg) {
    if let Kind::RfReceiver { frequency } = &mut io.m(id).kind {
        *frequency = m.generic_int1;
    }
}

/// port: HBHFSensor.Load
#[crate::probe::hit]
fn hbhf_load(io: &mut Io, id: u64, m: &IoMsg) {
    if let Kind::Hbhf(h) = &mut io.m(id).kind {
        h.range = m.generic_int1;
    }
}

/// port: SeismicSensor.Load — the range; `SetVibrationLevel(0)` runs at ServerInit (`spawn`).
#[crate::probe::hit]
fn seismic_load(io: &mut Io, id: u64, m: &IoMsg) {
    if let Kind::Device(Device::Seismic(s)) = &mut io.m(id).kind {
        s.range = m.generic_int1;
    }
}

/// port: PowerCounter.Load
#[crate::probe::hit]
fn power_counter_load(io: &mut Io, id: u64, m: &IoMsg, generic_int3: i32) {
    if let Kind::Counter(c) = &mut io.m(id).kind {
        (c.counter_number, c.target_counter_number, c.reset_target_number) = (m.generic_int1, generic_int3, crate::math::cast::f32_i32(m.generic_float1));
    }
}

/// port: CustomDoorManipulator.Load — the paired door (its powerAction is `IoProto`'s).
#[crate::probe::hit]
fn custom_door_load(io: &mut Io, id: u64, m: &IoMsg) {
    if let Kind::CustomDoor(c) = &mut io.m(id).kind {
        c.target_door = (m.generic_ent_ref1 != 0).then_some(m.generic_ent_ref1);
    }
}
