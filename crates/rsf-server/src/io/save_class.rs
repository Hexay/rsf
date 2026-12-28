//! The graph classes' `Save` overrides, after `IOEntity.Save` (`super::save`): one fn per vanilla
//! override, dispatched by the node's kind.

use bevy_ecs::prelude::*;
use rsf_io::device::Device;
use rsf_io::graph::Node;
use rsf_io::kind::{Battery, DoorManipulator, Generator, Kind, PressButton, Timer};
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{self as pb, Entity as ProtoEntity, IOEntity as ProtoIo};

use super::IoState;
use crate::entity::save::SaveInfo;

/// The node's class override, if any.
pub fn save(world: &World, e: Entity, id: u64, n: &Node, info: SaveInfo, io: &mut ProtoIo, msg: &mut ProtoEntity) {
    match &n.kind {
        Kind::Battery(b) => battery_save(b, io),
        Kind::Timer(t) => timer_save(t, io),
        Kind::Branch { branch_amount } => branch_save(*branch_amount, io),
        Kind::PressButton(p) => press_button_save(p, io),
        Kind::RfBroadcaster { frequency } => rf_broadcaster_save(*frequency, info.for_disk, io),
        Kind::RfReceiver { frequency } => rf_receiver_save(*frequency, info.for_disk, io),
        Kind::DoorManipulator(d) => door_manipulator_save(d, io),
        Kind::CustomDoor(c) => io.generic_ent_ref1 = NetworkableId(c.target_door.unwrap_or(0)),
        Kind::Counter(c) => power_counter_save(n, c, io),
        Kind::Wheel(w) => water_wheel_save(w, info.for_disk, io),
        Kind::Windmill(w) => windmill_save(w, info.for_disk, info.game_time(world), io),
        Kind::Hbhf(h) => hbhf_save(h, io),
        Kind::Device(Device::Seismic(s)) => seismic_save(s, io),
        Kind::Liquid(x) => {
            let graph = &world.resource::<IoState>().io;
            if let Some(v) = x.catcher.as_ref().and_then(|_| rsf_io::oil::save_generic_float1(graph, id, info.for_disk)) {
                io.generic_float1 = v;
            }
            super::well::save(graph, id, msg);
            if x.pool {
                paddling_pool_save(graph, id, msg);
            }
        }
        Kind::Sprinkler(s) => sprinkler_save(world, s, info.for_disk, msg),
        Kind::Generator(g) => generator_save(g, info.for_disk, msg),
        Kind::Clock { .. } => msg.digital_clock = Some(Box::new(crate::deployable::electric::clock::save(world, e))),
        _ => {}
    }
}

/// port: ElectricBattery.Save
#[crate::probe::hit(vector = crate::vector::save_this)]
fn battery_save(b: &Battery, io: &mut ProtoIo) {
    io.generic_float1 = b.rust_watt_seconds;
}

/// port: TimerSwitch.Save
#[crate::probe::hit]
fn timer_save(t: &Timer, io: &mut ProtoIo) {
    (io.generic_float1, io.generic_float2) = (t.time_passed, t.timer_length);
}

/// port: ElectricalBranch.Save
#[crate::probe::hit]
fn branch_save(branch_amount: i32, io: &mut ProtoIo) {
    io.generic_int1 = branch_amount;
}

/// port: PressButton.Save
#[crate::probe::hit]
fn press_button_save(p: &PressButton, io: &mut ProtoIo) {
    io.generic_float1 = p.press_duration;
}

/// port: RFBroadcaster.Save — the frequency on disk only.
#[crate::probe::hit]
fn rf_broadcaster_save(frequency: i32, for_disk: bool, io: &mut ProtoIo) {
    if for_disk {
        io.generic_int1 = frequency;
    }
}

/// port: RFReceiver.Save — the frequency on disk only.
#[crate::probe::hit]
fn rf_receiver_save(frequency: i32, for_disk: bool, io: &mut ProtoIo) {
    if for_disk {
        io.generic_int1 = frequency;
    }
}

/// port: DoorManipulator.Save
#[crate::probe::hit]
fn door_manipulator_save(d: &DoorManipulator, io: &mut ProtoIo) {
    io.generic_ent_ref1 = NetworkableId(d.entity_ref);
    io.generic_int1 = d.power_action;
}

/// port: PowerCounter.Save — genericInt2 = `GetPassthroughAmount(0)`, read-only: PowerCounter's,
/// then IOEntity's.
#[crate::probe::hit]
fn power_counter_save(n: &Node, c: &rsf_io::logic::Counter, io: &mut ProtoIo) {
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

/// port: ElectricWaterWheel.Save — network only.
#[crate::probe::hit(vector = crate::vector::save_this)]
fn water_wheel_save(w: &rsf_io::wheel::Wheel, for_disk: bool, io: &mut ProtoIo) {
    if !for_disk {
        io.generic_float1 = w.server_water_speed;
        io.generic_ent_ref1 = NetworkableId(w.mountable_ref.unwrap_or(0));
    }
}

/// port: ElectricWindmill.Save — network only: the save time and wind speed.
#[crate::probe::hit(vector = crate::vector::save_this)]
fn windmill_save(w: &rsf_io::windmill::Windmill, for_disk: bool, time: f32, io: &mut ProtoIo) {
    if !for_disk {
        (io.generic_float1, io.generic_float2) = (time, w.server_wind_speed);
    }
}

/// port: HBHFSensor.Save
#[crate::probe::hit]
fn hbhf_save(h: &rsf_io::detector::Hbhf, io: &mut ProtoIo) {
    io.generic_int1 = h.range;
}

/// port: SeismicSensor.Save
#[crate::probe::hit]
fn seismic_save(s: &rsf_io::device::sensors::Seismic, io: &mut ProtoIo) {
    io.generic_int1 = s.range;
}

/// PaddlingPool.Save (`rsf_io::saves::pool_save`): `waterPool.fillAmount`.
fn paddling_pool_save(graph: &rsf_io::graph::Io, id: u64, msg: &mut ProtoEntity) {
    let fill_amount = rsf_io::saves::pool_save(graph, id);
    msg.water_pool = Some(Box::new(pb::WaterPool { fill_amount }));
}

/// port: Sprinkler.Save — `currentFuelType` on disk.
#[crate::probe::hit(vector = crate::vector::save_this)]
fn sprinkler_save(world: &World, s: &rsf_io::sprinkler::Sprinkler, for_disk: bool, msg: &mut ProtoEntity) {
    if !for_disk {
        return;
    }
    let defs = world.resource::<crate::truth::ItemDefinitions>();
    let current_fuel_type = s.fuel_type.as_deref().and_then(|f| defs.by_name(f)).map_or(0, |d| d.itemid);
    msg.sprinkler = Some(Box::new(pb::Sprinkler { current_fuel_type }));
}

/// port: ElectricGenerator.Save — `electricGenerator` on disk (puzzleReset: `persist::disk`).
#[crate::probe::hit]
fn generator_save(g: &Generator, for_disk: bool, msg: &mut ProtoEntity) {
    if for_disk {
        msg.electric_generator = Some(Box::new(pb::ElectricGenerator { required_powergrid_stage: g.required_powergrid_stage }));
    }
}

/// SlidingProgressDoor.Save / WheelSwitch.Save: `sphereEntity.radius`.
pub fn sphere_radius(kind: &Kind, msg: &mut ProtoEntity) {
    match kind {
        Kind::ProgressDoor(d) if d.sliding.is_some() => sliding_progress_door_save(d, msg),
        Kind::WheelSwitch(w) => wheel_switch_save(w, msg),
        _ => {}
    }
}

/// port: SlidingProgressDoor.Save
#[crate::probe::hit]
fn sliding_progress_door_save(d: &rsf_io::kinetic::ProgressDoor, msg: &mut ProtoEntity) {
    msg.sphere_entity = Some(Box::new(pb::SphereEntity { radius: d.stored_energy }));
}

/// port: WheelSwitch.Save
#[crate::probe::hit]
fn wheel_switch_save(w: &rsf_io::kinetic::WheelSwitch, msg: &mut ProtoEntity) {
    msg.sphere_entity = Some(Box::new(pb::SphereEntity { radius: w.rotate_progress }));
}
