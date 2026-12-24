//! IOEntity's virtual methods: each call goes to the most-derived override of the entity's class.
//! Default arms go through `device::virt` (the `Kind::Device` classes), then the base.

use crate::device::virt as device;
use crate::graph::Io;
use crate::kind::Kind;
use crate::{base, battery, dividers, doors, gates, lights, logic, monument, rf, switches, turret};

fn kind(io: &Io, id: u64) -> &Kind {
    let k = &io.n(id).kind;
    k.unported();
    k
}

pub fn update_from_input(io: &mut Io, id: u64, amount: i32, slot: i32) {
    match kind(io, id) {
        Kind::And(_) => gates::and_update_from_input(io, id, amount, slot),
        Kind::Or(_) => gates::or_update_from_input(io, id, amount, slot),
        Kind::Xor(_) => gates::xor_update_from_input(io, id, amount, slot),
        Kind::Combiner(_) => gates::combiner_update_from_input(io, id, amount, slot),
        Kind::Blocker(_) => gates::blocker_update_from_input(io, id, amount, slot),
        Kind::FlipFlop(_) => logic::ff_update_from_input(io, id, amount, slot),
        Kind::Counter(_) => logic::counter_update_from_input(io, id, amount, slot),
        Kind::Rand(_) => logic::rand_update_from_input(io, id, amount, slot),
        Kind::Timer(_) => switches::timer_update_from_input(io, id, amount, slot),
        Kind::CustomDoor(_) => doors::custom_update_from_input(io, id, amount, slot),
        Kind::RfBroadcaster { .. } => rf::broadcaster_update_from_input(io, id, amount, slot),
        Kind::RfReceiver { .. } => rf::receiver_update_from_input(io, id, amount, slot),
        Kind::Igniter(_) => crate::igniter::update_from_input(io, id, amount, slot),
        Kind::Tesla(_) => crate::tesla::update_from_input(io, id, amount, slot),
        Kind::Neon(_) => crate::neon::update_from_input(io, id, amount, slot),
        _ => device::update_from_input(io, id, amount, slot),
    }
}

pub fn update_outputs(io: &mut Io, id: u64) {
    match kind(io, id) {
        Kind::Generator(_) => switches::generator_update_outputs(io, id),
        Kind::FlipFlop(_) => logic::ff_update_outputs(io, id),
        Kind::Liquid(x) if x.pump.is_some() => crate::pump::update_outputs(io, id),
        Kind::Liquid(_) => crate::liquid::update_outputs(io, id),
        _ => device::update_outputs(io, id),
    }
}

pub fn update_has_power(io: &mut Io, id: u64, amount: i32, slot: i32) {
    match kind(io, id) {
        Kind::And(_) | Kind::Or(_) | Kind::Xor(_) | Kind::Combiner(_) | Kind::Blocker(_) => gates::update_has_power(io, id, amount, slot),
        Kind::Switch | Kind::FluidSwitch(_) => switches::switch_update_has_power(io, id, amount, slot),
        Kind::Timer(_) => switches::timer_update_has_power(io, id, amount, slot),
        Kind::CustomDoor(_) => doors::custom_update_has_power(io, id, amount, slot),
        Kind::FlipFlop(_) | Kind::Counter(_) => logic::update_has_power_slot0(io, id, amount, slot),
        Kind::Rand(_) => gates::update_has_power(io, id, amount, slot),
        Kind::Hbhf(_) => crate::detector::update_has_power(io, id, amount, slot),
        Kind::Sprinkler(_) => crate::sprinkler::update_has_power(io, id, amount, slot),
        Kind::Biofuel(_) => crate::biofuel::update_has_power(io, id, amount, slot),
        Kind::Elevator(_) => crate::elevator::update_has_power(io, id, amount, slot),
        Kind::Spooky(_) => crate::spooky::update_has_power(io, id, amount, slot),
        Kind::Strobe(_) => crate::strobe::update_has_power(io, id, amount, slot),
        Kind::Laser => crate::laser::update_has_power(io, id, amount, slot),
        Kind::Clock { .. } => crate::clock::update_has_power(io, id, amount, slot),
        Kind::Fog(_) => crate::fog::update_has_power(io, id, amount, slot),
        Kind::Neon(_) => crate::neon::update_has_power(io, id, amount, slot),
        // port: IndustrialCrafter.UpdateHasPower — empty
        Kind::Crafter => {}
        // port: IndustrialConveyor.UpdateHasPower — empty
        Kind::Conveyor(_) => {}
        Kind::Cctv => crate::remote::update_has_power(io, id, amount, slot),
        Kind::Liquid(x) if x.pump.is_some() || powered_purifier(x) => flags_hooked(io, id, amount, slot),
        Kind::Plain { .. } if io.n(id).ty == "SearchLight" || crate::audio::is_listener(&io.n(id).ty) => flags_hooked(io, id, amount, slot),
        Kind::Device(_) if io.n(id).ty == "ModularCarGarage" => flags_hooked(io, id, amount, slot),
        _ => device::update_has_power(io, id, amount, slot),
    }
}

/// `SetFlagLocal(Reserved8)` runs `OnFlagsChanged` for the classes that override it.
fn flags_hooked(io: &mut Io, id: u64, amount: i32, slot: i32) {
    let old = io.n(id).flags;
    base::update_has_power(io, id, amount, slot);
    if io.n(id).flags != old {
        on_flags_changed(io, id, old);
    }
}

pub fn get_has_power(io: &mut Io, id: u64, amount: i32, slot: i32) -> bool {
    match kind(io, id) {
        Kind::Generator(_) => switches::generator_get_has_power(io, id, amount, slot),
        Kind::OilSwitch { .. } => monument::oil_get_has_power(io, id, amount, slot),
        Kind::PowergridAccess { .. } => monument::access_get_has_power(io, id, amount, slot),
        _ => base::get_has_power(io, id, amount, slot),
    }
}

pub fn io_state_changed(io: &mut Io, id: u64, amount: i32, slot: i32) {
    match kind(io, id) {
        Kind::Battery(_) => battery::io_state_changed(io, id, amount, slot),
        Kind::FluidSwitch(_) => crate::fluid_switch::io_state_changed(io, id, amount, slot),
        Kind::Or(_) | Kind::Xor(_) | Kind::Blocker(_) | Kind::Rand(_) => gates::io_state_changed(io, id, amount, slot),
        Kind::DoorManipulator(_) => doors::io_state_changed(io, id, amount, slot),
        Kind::CustomDoor(_) => doors::custom_io_state_changed(io, id, amount, slot),
        Kind::Light { .. } => lights::io_state_changed(io, id, amount, slot),
        Kind::CeilingLight { .. } => lights::ceiling_io_state_changed(io, id, amount, slot),
        Kind::CardReader => monument::card_reader_io_state_changed(io, id, amount, slot),
        Kind::FlowRestrictor { .. } => monument::restrictor_io_state_changed(io, id, amount, slot),
        Kind::AutoTurret(_) => turret::io_state_changed(io, id, amount, slot),
        Kind::Crafter => crate::crafter::io_state_changed(io, id, amount, slot),
        Kind::StorageAdaptor { .. } => crate::adaptor::io_state_changed(io, id, amount, slot),
        Kind::Conveyor(_) => crate::conveyor::io_state_changed(io, id, amount, slot),
        Kind::Hopper => crate::hopper::io_state_changed(io, id, amount, slot),
        Kind::Plain { .. } if io.n(id).ty == crate::fridge::TYPE => crate::fridge::io_state_changed(io, id, amount, slot),
        _ => device::io_state_changed(io, id, amount, slot),
    }
}

pub fn get_passthrough_amount(io: &mut Io, id: u64, slot: i32) -> i32 {
    match kind(io, id) {
        Kind::Battery(_) => battery::get_passthrough_amount(io, id, slot),
        Kind::FluidSwitch(_) => crate::fluid_switch::get_passthrough_amount(io, id, slot),
        Kind::Generator(_) => switches::generator_get_passthrough_amount(io, id, slot),
        Kind::Switch => switches::switch_get_passthrough_amount(io, id, slot),
        Kind::Timer(_) => switches::timer_get_passthrough_amount(io, id, slot),
        Kind::Elevator(x) if x.is_static => crate::elevator::static_get_passthrough_amount(io, id, slot),
        Kind::Branch { .. } => dividers::branch_get_passthrough_amount(io, id, slot),
        Kind::Splitter => dividers::splitter_get_passthrough_amount(io, id, slot),
        Kind::And(_) | Kind::Or(_) | Kind::Xor(_) | Kind::Combiner(_) | Kind::Blocker(_) => gates::get_passthrough_amount(io, id, slot),
        Kind::CardReader => monument::card_reader_get_passthrough_amount(io, id, slot),
        Kind::PressButton(_) => monument::press_get_passthrough_amount(io, id, slot),
        Kind::DummySwitch { .. } => monument::dummy_get_passthrough_amount(io, id, slot),
        Kind::FlowRestrictor { .. } => monument::restrictor_get_passthrough_amount(io, id, slot),
        Kind::Microphone { .. } => monument::mic_get_passthrough_amount(io, id, slot),
        Kind::AutoTurret(_) => turret::get_passthrough_amount(io, id, slot),
        Kind::RfReceiver { .. } => rf::receiver_get_passthrough_amount(io, id, slot),
        Kind::Solar(_) => crate::solar::get_passthrough_amount(io, id, slot),
        Kind::Wheel(_) => crate::wheel::get_passthrough_amount(io, id, slot),
        Kind::FlipFlop(_) => logic::ff_get_passthrough_amount(io, id, slot),
        Kind::Counter(_) => logic::counter_get_passthrough_amount(io, id, slot),
        Kind::Rand(_) => logic::rand_get_passthrough_amount(io, id, slot),
        Kind::Windmill(_) => crate::windmill::get_passthrough_amount(io, id, slot),
        Kind::Hbhf(_) => crate::detector::get_passthrough_amount(io, id, slot),
        Kind::PressurePad(_) => crate::pad::get_passthrough_amount(io, id, slot),
        Kind::Laser => crate::laser::get_passthrough_amount(io, id, slot),
        Kind::Clock { .. } => crate::clock::get_passthrough_amount(io, id, slot),
        Kind::StorageMonitor => crate::storage_monitor::get_passthrough_amount(io, id, slot),
        Kind::Liquid(x) if x.pump.is_some() => crate::pump::get_passthrough_amount(io, id, slot),
        Kind::Tank(_) => crate::tank::get_passthrough_amount(io, id, slot),
        Kind::Biofuel(_) => crate::biofuel::get_passthrough_amount(io, id, slot),
        Kind::StorageAdaptor { .. } => crate::adaptor::get_current_energy(io, id),
        Kind::Conveyor(_) => crate::conveyor::get_passthrough_amount(io, id, slot),
        _ => device::get_passthrough_amount(io, id, slot),
    }
}

pub fn get_current_energy(io: &mut Io, id: u64) -> i32 {
    match kind(io, id) {
        Kind::Battery(_) => battery::get_current_energy(io, id),
        Kind::Generator(_) => switches::generator_get_current_energy(io, id),
        Kind::PowergridAccess { .. } => monument::access_get_current_energy(io, id),
        Kind::Liquid(_) => crate::liquid::get_current_energy(io, id),
        Kind::StorageAdaptor { .. } => crate::adaptor::get_current_energy(io, id),
        _ => base::get_current_energy(io, id),
    }
}

pub fn calculate_current_energy(io: &mut Io, id: u64, amount: i32, slot: i32) -> i32 {
    match kind(io, id) {
        Kind::Generator(_) => switches::generator_calculate_current_energy(io, id, amount, slot),
        Kind::Switch | Kind::FluidSwitch(_) => switches::switch_calculate_current_energy(io, id, amount, slot),
        Kind::PowergridAccess { .. } => monument::access_calculate_current_energy(io, id, amount, slot),
        Kind::Microphone { .. } => monument::mic_calculate_current_energy(io, id, amount, slot),
        Kind::Liquid(_) => crate::liquid::calculate_current_energy(io, id, amount, slot),
        Kind::Sprinkler(_) => crate::sprinkler::calculate_current_energy(io, id, amount, slot),
        _ => device::calculate_current_energy(io, id, amount, slot),
    }
}

pub fn desired_power(io: &mut Io, id: u64, input: i32) -> i32 {
    match kind(io, id) {
        Kind::Battery(_) => battery::desired_power(io, id, input),
        Kind::Microphone { .. } => monument::mic_desired_power(io, id, input),
        Kind::Sprinkler(_) => crate::sprinkler::desired_power(io, id, input),
        Kind::Biofuel(_) => crate::biofuel::desired_power(io, id, input),
        Kind::Igniter(_) => crate::igniter::desired_power(io, id, input),
        Kind::Tesla(_) => crate::tesla::desired_power(io, id, input),
        Kind::Neon(_) => crate::neon::desired_power(io, id, input),
        // port: Elevator.DesiredPower — 5, whatever the slot or energy
        Kind::Elevator(_) => crate::elevator::CONSUMPTION,
        Kind::Hopper => crate::hopper::desired_power(io, id, input),
        _ => device::desired_power(io, id, input),
    }
}

pub fn wants_power(io: &mut Io, id: u64, input: i32) -> bool {
    match kind(io, id) {
        Kind::Battery(_) => battery::wants_power(io, id, input),
        Kind::Switch | Kind::FluidSwitch(_) => switches::switch_wants_power(io, id, input),
        Kind::Timer(_) => switches::timer_wants_power(io, id, input),
        Kind::CustomDoor(_) => doors::custom_wants_power(io, id, input),
        Kind::DummySwitch { .. } => monument::dummy_wants_power(io, id, input),
        Kind::RfReceiver { .. } => crate::trace::traced(io, "RFReceiver.WantsPower", Some(id), || vec![("inputIndex", crate::trace::int(input))], |io| io.n(id).has(crate::graph::ON)),
        Kind::RfBroadcaster { .. } => crate::trace::traced(io, "RFBroadcaster.WantsPower", Some(id), || vec![("inputIndex", crate::trace::int(input))], |_| true),
        Kind::And(_) | Kind::Or(_) | Kind::Xor(_) | Kind::Blocker(_) => gates::wants_power(io, id, input),
        Kind::Counter(_) => logic::counter_wants_power(io, id, input),
        Kind::Rand(_) => logic::rand_wants_power(io, id, input),
        Kind::FlipFlop(_) => crate::trace::traced(io, "ElectricalDFlipFlop.WantsPower", Some(id), || vec![("inputIndex", crate::trace::int(input))], |_| input == 0),
        Kind::Crafter => crate::trace::traced(io, "IndustrialCrafter.WantsPower", Some(id), || vec![("inputIndex", crate::trace::int(input))], |_| input == 1),
        Kind::Conveyor(_) => crate::trace::traced(io, "IndustrialConveyor.WantsPower", Some(id), || vec![("inputIndex", crate::trace::int(input))], |_| input == 1),
        _ => device::wants_power(io, id, input),
    }
}

pub fn wants_passthrough_power(io: &mut Io, id: u64) -> bool {
    match kind(io, id) {
        Kind::Timer(_) => switches::timer_wants_passthrough_power(io, id),
        Kind::Crafter => crate::trace::traced(io, "IndustrialCrafter.WantsPassthroughPower", Some(id), Vec::new, |_| false),
        _ => crate::trace::traced(io, "IOEntity.WantsPassthroughPower", Some(id), Vec::new, |_| true),
    }
}

pub fn reset_io_state(io: &mut Io, id: u64) {
    match kind(io, id) {
        Kind::Switch | Kind::FluidSwitch(_) => switches::switch_reset_io_state(io, id),
        Kind::Clock { .. } => crate::clock::reset_io_state(io, id),
        Kind::Timer(_) => switches::timer_reset_io_state(io, id),
        Kind::Light { .. } => lights::reset_io_state(io, id),
        Kind::CardReader => monument::card_reader_reset_io_state(io, id),
        Kind::PressButton(_) => monument::press_reset_io_state(io, id),
        Kind::DummySwitch { .. } => monument::reset_on(io, id, "DummySwitch.ResetIOState"),
        Kind::RfReceiver { .. } => monument::reset_on(io, id, "RFReceiver.ResetIOState"),
        Kind::FlowRestrictor { gear: Some(_), .. } => crate::gearbox::reset_io_state(io, id),
        Kind::Tank(_) => crate::tank::reset_io_state(io, id),
        Kind::FlowRestrictor { .. } => monument::restrictor_reset_io_state(io, id),
        Kind::OilSwitch { .. } => monument::oil_reset_io_state(io, id),
        Kind::ProgressDoor(_) => crate::kinetic::progress_reset_io_state(io, id),
        Kind::WheelSwitch(_) => crate::kinetic::cancel_player_rotation(io, id),
        _ => device::reset_io_state(io, id),
    }
}

pub fn on_circuit_changed(io: &mut Io, id: u64, force: bool) {
    match kind(io, id) {
        Kind::Battery(_) => battery::on_circuit_changed(io, id, force),
        Kind::Splitter => dividers::splitter_on_circuit_changed(io, id, force),
        Kind::Liquid(_) => crate::liquid::on_circuit_changed(io, id, force),
        _ => base::on_circuit_changed(io, id, force),
    }
}

pub fn powered_purifier(x: &crate::liquid::Liquid) -> bool {
    x.purifier.as_ref().is_some_and(|p| p.powered.is_some())
}

/// `OnFlagsChanged(old, next)` of the classes whose override the graph models.
pub fn on_flags_changed(io: &mut Io, id: u64, old: i32) {
    if let Kind::Liquid(x) = &io.n(id).kind
        && x.pump.is_some()
    {
        crate::pump::on_flags_changed(io, id, old);
    } else if let Kind::Liquid(x) = &io.n(id).kind
        && powered_purifier(x)
    {
        crate::purifier::on_flags_changed(io, id, old);
    } else if let Kind::Laser = &io.n(id).kind {
        crate::laser::on_flags_changed(io, id, old);
    } else if io.n(id).ty == "SearchLight" {
        crate::lights::search_light_on_flags_changed(io, id, old);
    } else if crate::audio::is_listener(&io.n(id).ty) {
        crate::audio::on_flags_changed(io, id, old);
    } else if let Kind::Crafter = &io.n(id).kind {
        crate::crafter::on_flags_changed(io, id, old);
    } else if let Kind::Conveyor(_) = &io.n(id).kind {
        crate::conveyor::on_flags_changed(io, id, old);
    } else if let Kind::Hopper = &io.n(id).kind {
        crate::hopper::on_flags_changed(io, id, old);
    } else if io.n(id).ty == "ModularCarGarage" {
        crate::garage::on_flags_changed(io, id, old);
    }
}

/// `SetFuelType(def, source)`: empty in the base.
pub fn set_fuel_type(io: &mut Io, id: u64, def: Option<&str>, source: Option<u64>) {
    if let Kind::Sprinkler(_) = kind(io, id) {
        crate::sprinkler::set_fuel_type(io, id, def, source);
    }
}

/// `SetSwitch(wantsOn)`.
pub fn set_switch(io: &mut Io, id: u64, on: bool) {
    match kind(io, id) {
        Kind::FluidSwitch(_) => crate::fluid_switch::set_switch(io, id, on),
        Kind::Crafter => crate::crafter::set_switch(io, id, on),
        Kind::Conveyor(_) => crate::conveyor::set_switch(io, id, on),
        _ => switches::switch_set_switch(io, id, on),
    }
}

pub fn init(io: &mut Io, id: u64) {
    device::init(io, id);
}
