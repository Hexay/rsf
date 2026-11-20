//! `IOEntity.Save` and the classes' generic fields, from the node and the entity's [`IoProto`].

use bevy_ecs::prelude::*;
use rsf_io::kind::Kind;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, IOEntityIOConnection as ProtoSlot};

use super::IoState;
use super::spawn::IoProto;
use crate::entity::Networkable;
use crate::entity::save::SaveInfo;

fn connect(p: &mut ProtoSlot, s: &rsf_io::graph::Slot) {
    p.connected_id = NetworkableId(s.connected.unwrap_or(0));
    p.connected_to_slot = s.connected_to_slot;
    p.in_use = s.connected.is_some();
}

/// port: IOEntity.Save
/// port: ElectricBattery.Save
/// port: TimerSwitch.Save
/// port: ElectricalBranch.Save
/// port: PressButton.Save
/// port: RFBroadcaster.Save
/// port: RFReceiver.Save
/// port: DoorManipulator.Save
/// port: PowerCounter.Save
/// port: ElectricWaterWheel.Save
/// port: ElectricWindmill.Save
/// port: HBHFSensor.Save
/// port: Sprinkler.Save
/// port: ElectricGenerator.Save — `electricGenerator` on disk (puzzleReset: `persist::disk`)
/// port: SeismicSensor.Save
/// port: SlidingProgressDoor.Save
/// port: WheelSwitch.Save
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    let Some(id) = world.get::<Networkable>(e).map(|n| n.id.0) else { return };
    let Some(n) = world.get_resource::<IoState>().and_then(|s| s.io.nodes.get(&id)) else { return };
    let Some(proto) = world.get::<IoProto>(e) else { return };
    let mut io = proto.0.clone();
    for (p, s) in io.inputs.iter_mut().zip(&n.inputs) {
        connect(p, s);
    }
    for (k, (p, s)) in io.outputs.iter_mut().zip(&n.outputs).enumerate() {
        connect(p, s);
        if proto.1.get(k).copied().flatten() != s.connected {
            p.line_point_list.clear();
            p.line_anchor_list.clear();
        }
    }
    match &n.kind {
        Kind::Battery(b) => io.generic_float1 = b.rust_watt_seconds,
        Kind::Timer(t) => (io.generic_float1, io.generic_float2) = (t.time_passed, t.timer_length),
        Kind::Branch { branch_amount } => io.generic_int1 = *branch_amount,
        Kind::PressButton(p) => io.generic_float1 = p.press_duration,
        Kind::RfBroadcaster { frequency } | Kind::RfReceiver { frequency } if info.for_disk => io.generic_int1 = *frequency,
        Kind::DoorManipulator(d) => {
            io.generic_ent_ref1 = NetworkableId(d.entity_ref);
            io.generic_int1 = d.power_action;
        }
        Kind::CustomDoor(c) => io.generic_ent_ref1 = NetworkableId(c.target_door.unwrap_or(0)),
        Kind::Counter(c) => {
            // GetPassthroughAmount(0), read-only: PowerCounter's, then IOEntity's
            let used = n.cached_outputs_used.max(1);
            let through = if n.has(rsf_io::graph::RESERVED3) {
                n.current_energy.max(0)
            } else if c.counter_number >= c.target_counter_number && !n.outputs.is_empty() {
                n.current_energy.max(0) / used
            } else {
                0
            };
            (io.generic_int1, io.generic_int2, io.generic_int3) = (c.counter_number, through, c.target_counter_number);
            io.generic_float1 = c.reset_target_number as f32;
        }
        Kind::Wheel(w) if !info.for_disk => {
            io.generic_float1 = w.server_water_speed;
            io.generic_ent_ref1 = NetworkableId(w.mountable_ref.unwrap_or(0));
        }
        Kind::Windmill(w) if !info.for_disk => (io.generic_float1, io.generic_float2) = (info.time, w.server_wind_speed),
        Kind::Hbhf(h) => io.generic_int1 = h.range,
        // SeismicSensor.Save
        Kind::Device(rsf_io::device::Device::Seismic(s)) => io.generic_int1 = s.range,
        Kind::Liquid(x) => {
            let graph = &world.resource::<IoState>().io;
            if let Some(v) = x.catcher.as_ref().and_then(|_| rsf_io::oil::save_generic_float1(graph, id, info.for_disk)) {
                io.generic_float1 = v;
            }
        }
        _ => {}
    }
    // SlidingProgressDoor.Save / WheelSwitch.Save
    let radius = match &n.kind {
        Kind::ProgressDoor(d) if d.sliding.is_some() => Some(d.stored_energy),
        Kind::WheelSwitch(w) => Some(w.rotate_progress),
        _ => None,
    };
    if let Kind::Sprinkler(s) = &n.kind
        && info.for_disk
    {
        let defs = world.resource::<crate::truth::ItemDefinitions>();
        let current_fuel_type = s.fuel_type.as_deref().and_then(|f| defs.by_name(f)).map_or(0, |d| d.itemid);
        msg.sprinkler = Some(Box::new(rsf_proto::generated::protobuf::Sprinkler { current_fuel_type }));
    }
    // PaddlingPool.Save
    if matches!(&n.kind, Kind::Liquid(x) if x.pool) {
        let fill_amount = rsf_io::pool::fill_level(&world.resource::<IoState>().io, id);
        msg.water_pool = Some(Box::new(rsf_proto::generated::protobuf::WaterPool { fill_amount }));
    }
    if let Kind::Generator(g) = &n.kind
        && info.for_disk
    {
        let stage = g.required_powergrid_stage;
        msg.electric_generator = Some(Box::new(rsf_proto::generated::protobuf::ElectricGenerator { required_powergrid_stage: stage }));
    }
    if let Kind::Clock { .. } = &n.kind {
        msg.digital_clock = Some(Box::new(crate::deployable::electric::clock::save(world, e)));
    }
    if info.for_disk {
        super::disk_fields::save(world, e, &n.kind, msg);
    }
    super::industrial::save(world, e, &n.kind, info.for_disk, msg);
    super::audio::save(world, e, id, msg);
    if let Some(radius) = radius {
        msg.sphere_entity = Some(Box::new(rsf_proto::generated::protobuf::SphereEntity { radius }));
    }
    msg.io_entity = Some(Box::new(io));
}
