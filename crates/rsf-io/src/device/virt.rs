//! IOEntity's virtual methods for [`Device`]s: `crate::virt`'s default arms land here; anything a
//! device doesn't override goes on to the base.

use super::{Device, cable, fuel, media, reactive, sam, sensors};
use crate::base;
use crate::graph::Io;
use crate::kind::Kind;

fn device(io: &Io, id: u64) -> Option<&Device> {
    match &io.n(id).kind {
        Kind::Device(d) => Some(d),
        _ => None,
    }
}

pub fn update_from_input(io: &mut Io, id: u64, amount: i32, slot: i32) {
    match device(io, id) {
        Some(Device::FuelGenerator(_)) => fuel::update_from_input(io, id, amount, slot),
        Some(Device::Reactive(_)) => reactive::update_from_input(io, id, amount, slot),
        Some(Device::SamSite(_)) => sam::update_from_input(io, id, amount, slot),
        _ => base::update_from_input(io, id, amount, slot),
    }
}

pub fn update_outputs(io: &mut Io, id: u64) {
    match device(io, id) {
        Some(Device::CableTunnel(_)) => cable::tunnel_update_outputs(io, id),
        _ => base::update_outputs(io, id),
    }
}

pub fn update_has_power(io: &mut Io, id: u64, amount: i32, slot: i32) {
    match device(io, id) {
        Some(Device::Seismic(_)) => sensors::seismic_update_has_power(io, id, amount, slot),
        Some(Device::SamSite(_)) => sam::update_has_power(io, id, amount, slot),
        Some(Device::FurnaceIo { .. }) => cable::furnace_update_has_power(io, id, amount, slot),
        Some(Device::BoomBox { .. }) => media::box_update_has_power(io, id, amount, slot),
        _ => base::update_has_power(io, id, amount, slot),
    }
}

pub fn io_state_changed(io: &mut Io, id: u64, amount: i32, slot: i32) {
    match device(io, id) {
        Some(Device::SmartAlarm { .. }) => sensors::alarm_io_state_changed(io, id, amount, slot),
        Some(Device::CableTunnel(_)) => cable::tunnel_io_state_changed(io, id, amount, slot),
        Some(Device::CommandBlock { .. }) => cable::command_io_state_changed(io, id, amount, slot),
        Some(Device::CarGarage { .. }) => cable::garage_io_state_changed(io, id, amount, slot),
        _ => base::io_state_changed(io, id, amount, slot),
    }
}

pub fn get_passthrough_amount(io: &mut Io, id: u64, slot: i32) -> i32 {
    match device(io, id) {
        Some(Device::FuelGenerator(_)) => fuel::get_passthrough_amount(io, id, slot),
        Some(Device::Seismic(_)) => sensors::seismic_get_passthrough_amount(io, id, slot),
        Some(Device::Reactive(_)) => reactive::get_passthrough_amount(io, id, slot),
        Some(Device::SamSite(_)) => sam::get_passthrough_amount(io, id, slot),
        Some(Device::BoomBox { .. }) => media::box_get_passthrough_amount(io, id, slot),
        Some(Device::Telephone { .. }) => media::phone_get_passthrough_amount(io, id, slot),
        _ => base::get_passthrough_amount(io, id, slot),
    }
}

pub fn calculate_current_energy(io: &mut Io, id: u64, amount: i32, slot: i32) -> i32 {
    match device(io, id) {
        Some(Device::FuelGenerator(_)) => fuel::calculate_current_energy(io, id, amount, slot),
        Some(Device::BoomBox { .. }) => media::box_calculate_current_energy(io, id, amount, slot),
        _ => base::calculate_current_energy(io, id, amount, slot),
    }
}

pub fn desired_power(io: &mut Io, id: u64, input: i32) -> i32 {
    match device(io, id) {
        Some(Device::FurnaceIo { .. }) => cable::furnace_desired_power(io, id, input),
        Some(Device::BoomBox { .. }) => media::box_desired_power(io, id, input),
        _ => base::desired_power(io, id, input),
    }
}

pub fn wants_power(io: &mut Io, id: u64, input: i32) -> bool {
    let args = || vec![("inputIndex", crate::trace::int(input))];
    match device(io, id) {
        Some(Device::CableTunnel(_)) => crate::trace::traced(io, "CableTunnel.WantsPower", Some(id), args, |_| true),
        _ => crate::trace::traced(io, "IOEntity.WantsPower", Some(id), args, |_| true),
    }
}

pub fn reset_io_state(io: &mut Io, id: u64) {
    match device(io, id) {
        Some(Device::Seismic(_)) => sensors::seismic_reset_io_state(io, id),
        _ => base::reset_io_state(io, id),
    }
}

pub fn init(io: &mut Io, id: u64) {
    match device(io, id) {
        Some(Device::FuelGenerator(_)) => fuel::init(io, id),
        Some(Device::CarGarage { .. }) => {
            cable::garage_refresh_on_off_state(io, id);
            crate::conn::init(io, id);
        }
        _ => crate::conn::init(io, id),
    }
}

/// A device's invoke by its vanilla method name; false when `id` has none by that name.
pub fn run_invoke(io: &mut Io, id: u64, name: &str) -> bool {
    match (device(io, id), name) {
        (Some(Device::FuelGenerator(_)), fuel::FUEL_CONSUMPTION) => fuel::fuel_consumption(io, id),
        (Some(Device::Seismic(_)), sensors::SET_OFF) => sensors::set_off(io, id),
        (Some(Device::Reactive(_)), reactive::RESET_TARGET) => reactive::reset_target(io, id),
        _ => return false,
    }
    true
}
