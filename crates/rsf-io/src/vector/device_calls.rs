//! Vanilla `Type.Method` → the `crate::device`, `hopper`, `crude`, `tank` and `treatment` ports
//! (the rest: `calls`).

use serde_json::Value;

use super::calls::{Args, Call, boolean, int, real, table, this};
use crate::device::{cable, fuel, media, reactive, sam, sensors};
use crate::graph::Io;
use crate::{crude, hopper, tank, treatment};
use crate::trace::ToVal;

table! {
    "IndustrialConveyor.SetSwitch" => |io, t, a| crate::conveyor::set_switch(io, t?, boolean(a, "wantsOn")?);
    "IndustrialConveyor.IOStateChanged" => |io, t, a| crate::conveyor::io_state_changed(io, t?, int(a, "inputAmount")?, int(a, "inputSlot")?);
    "IndustrialConveyor.GetPassthroughAmount" => |io, t, a| crate::conveyor::get_passthrough_amount(io, t?, int(a, "outputSlot")?);
    "FuelGenerator.UpdateFromInput" => |io, t, a| fuel::update_from_input(io, t?, int(a, "inputAmount")?, int(a, "inputSlot")?);
    "FuelGenerator.GetPassthroughAmount" => |io, t, a| fuel::get_passthrough_amount(io, t?, int(a, "outputSlot")?);
    "FuelGenerator.CalculateCurrentEnergy" => |io, t, a| fuel::calculate_current_energy(io, t?, int(a, "inputAmount")?, int(a, "inputSlot")?);
    "FuelGenerator.Init" => |io, t, a| fuel::init(io, t?);
    "FuelGenerator.UseFuel" => |io, t, a| fuel::use_fuel(io, t?, real(a, "seconds")?);
    "FuelGenerator.TurnOn" => |io, t, a| fuel::turn_on(io, t?);
    "FuelGenerator.TurnOff" => |io, t, a| fuel::turn_off(io, t?);
    "FuelGenerator.FuelConsumption" => |io, t, a| fuel::fuel_consumption(io, t?);
    "FuelGenerator.SetGeneratorState" => |io, t, a| fuel::set_generator_state(io, t?, boolean(a, "wantsOn")?);
    "SmartAlarm.IOStateChanged" => |io, t, a| sensors::alarm_io_state_changed(io, t?, int(a, "inputAmount")?, int(a, "inputSlot")?);
    "SeismicSensor.UpdateHasPower" => |io, t, a| sensors::seismic_update_has_power(io, t?, int(a, "inputAmount")?, int(a, "inputSlot")?);
    "SeismicSensor.GetPassthroughAmount" => |io, t, a| sensors::seismic_get_passthrough_amount(io, t?, int(a, "outputSlot")?);
    "SeismicSensor.ResetIOState" => |io, t, a| sensors::seismic_reset_io_state(io, t?);
    "SeismicSensor.SetVibrationLevel" => |io, t, a| sensors::set_vibration_level(io, t?, int(a, "value")?);
    "SeismicSensor.SetOff" => |io, t, a| sensors::set_off(io, t?);
    "SeismicSensor.SetRange" => |io, t, a| sensors::set_range(io, t?, int(a, "value")?);
    "ReactiveTarget.UpdateFromInput" => |io, t, a| reactive::update_from_input(io, t?, int(a, "inputAmount")?, int(a, "inputSlot")?);
    "ReactiveTarget.GetPassthroughAmount" => |io, t, a| reactive::get_passthrough_amount(io, t?, int(a, "outputSlot")?);
    "ReactiveTarget.LowerTarget" => |io, t, a| reactive::lower_target(io, t?);
    "ReactiveTarget.ResetTarget" => |io, t, a| reactive::reset_target(io, t?);
    "ReactiveTarget.QueueReset" => |io, t, a| reactive::queue_reset(io, t?);
    "ReactiveTarget.SendPowerBurst" => |io, t, a| reactive::send_power_burst(io, t?);
    "ReactiveTarget.IsLowered" => |io, t, a| reactive::is_lowered(io, t?);
    "IOEntity.TouchIOState" => |io, t, a| crate::base::touch_io_state(io, t?);
    "ElectricSwitch.ServerInit" => |io, t, a| crate::life::switch_server_init(io, t?);
    "SmartSwitch.ServerInit" => |io, t, a| crate::life::smart_switch_server_init(io, t?);
    "FluidSwitch.GetPassthroughAmount" => |io, t, a| crate::fluid_switch::get_passthrough_amount(io, t?, int(a, "outputSlot")?);
    "PoweredRemoteControlEntity.UpdateHasPower" => |io, t, a| crate::remote::update_has_power(io, t?, int(a, "inputAmount")?, int(a, "inputSlot")?);
    "ModularCarGarage.get_PlayerObstructingLift" => |io, t, a| crate::garage::player_obstructing_lift(io, t?);
    "ReactiveTarget.CanToggle" => |io, t, a| reactive::can_toggle(io, t?);
    "ReactiveTarget.CanLower" => |io, t, a| reactive::can_lower(io, t?);
    "ReactiveTarget.CanReset" => |io, t, a| reactive::can_reset(io, t?);
    "ElectricFurnaceIO.DesiredPower" => |io, t, a| cable::furnace_desired_power(io, t?, int(a, "inputIndex")?);
    "ElectricFurnaceIO.UpdateHasPower" => |io, t, a| cable::furnace_update_has_power(io, t?, int(a, "inputAmount")?, int(a, "inputSlot")?);
    "SamSite.UpdateFromInput" => |io, t, a| sam::update_from_input(io, t?, int(a, "inputAmount")?, int(a, "inputSlot")?);
    "SamSite.UpdateHasPower" => |io, t, a| sam::update_has_power(io, t?, int(a, "inputAmount")?, int(a, "inputSlot")?);
    "SamSite.GetPassthroughAmount" => |io, t, a| sam::get_passthrough_amount(io, t?, int(a, "outputSlot")?);
    "SamSite.MarkIODirty" => |io, t, a| sam::mark_io_dirty(io, t?);
    "SamSite.HasAmmo" => |io, t, a| sam::has_ammo(io, t?);
    "CableTunnel.IOStateChanged" => |io, t, a| cable::tunnel_io_state_changed(io, t?, int(a, "inputAmount")?, int(a, "inputSlot")?);
    "CableTunnel.UpdateOutputs" => |io, t, a| cable::tunnel_update_outputs(io, t?);
    "CommandBlock.IOStateChanged" => |io, t, a| cable::command_io_state_changed(io, t?, int(a, "inputAmount")?, int(a, "inputSlot")?);
    "DeployableBoomBox.UpdateHasPower" => |io, t, a| media::box_update_has_power(io, t?, int(a, "inputAmount")?, int(a, "inputSlot")?);
    "DeployableBoomBox.DesiredPower" => |io, t, a| media::box_desired_power(io, t?, int(a, "inputIndex")?);
    "DeployableBoomBox.GetPassthroughAmount" => |io, t, a| media::box_get_passthrough_amount(io, t?, int(a, "outputSlot")?);
    "DeployableBoomBox.CalculateCurrentEnergy" => |io, t, a| media::box_calculate_current_energy(io, t?, int(a, "inputAmount")?, int(a, "inputSlot")?);
    "Telephone.GetPassthroughAmount" => |io, t, a| media::phone_get_passthrough_amount(io, t?, int(a, "outputSlot")?);
    "StrobeLight.UpdateHasPower" => |io, t, a| crate::strobe::update_has_power(io, t?, int(a, "inputAmount")?, int(a, "inputSlot")?);
    "StrobeLight.SetStrobe" => |io, t, a| crate::strobe::set_strobe(io, t?, boolean(a, "wantsOn")?);
    "StrobeLight.ServerEnableStrobing" => |io, t, a| crate::strobe::server_enable_strobing(io, t?, boolean(a, "wantsOn")?);
    "Hopper.IOStateChanged" => |io, t, a| hopper::io_state_changed(io, t?, int(a, "inputAmount")?, int(a, "inputSlot")?);
    "Hopper.DesiredPower" => |io, t, a| hopper::desired_power(io, t?, int(a, "inputIndex")?);
    "Hopper.OnFlagsChanged" => |io, t, a| hopper::on_flags_changed(io, t?, int(a, "old")?);
    "LiquidContainerCrude.OnItemAddedOrRemoved" => |io, t, a| crude::on_item_added_or_removed(io, t?, boolean(a, "added")?);
    "WaterTreatmentWaterTank.IOInput" => |io, t, a| tank::io_input(io, t?, int(a, "inputType")?, real(a, "inputAmount")?, int(a, "slot")?);
    "WaterTreatmentWaterTank.TickWaterPressure" => |io, t, a| tank::tick_water_pressure(io, t?);
    "WaterTreatmentWaterTank.ResetIOState" => |io, t, a| tank::reset_io_state(io, t?);
    "WaterTreatmentWaterTank.get_PressureAsPercentage" => |io, t, a| tank::pressure_as_percentage(io, t?);
    "WaterTreatmentWaterTank.GetPassthroughAmount" => |io, t, a| tank::get_passthrough_amount(io, t?, int(a, "outputSlot")?);
    "WaterTreatmentWaterTank.force_pressure" => |io, t, a| tank::force_pressure(io, console(a), console(a).parse().unwrap_or(200));
    "WaterTreatmentWaterTank.debug_wtp_pressure" => |io, t, a| tank::debug_pressure(io);
    "WaterTreatmentFlowRateBroadcast.Refresh" => |io, t, a| treatment::refresh(io);
    "WaterTreatmentFlowRateBroadcast.force_flow_rate" => |io, t, a| treatment::force_flow_rate(io, console(a), console(a).parse().unwrap_or(-1.0));
    "WaterTreatmentFlowRateBroadcast.get_num_listeners" => |io, t, a| treatment::get_num_listeners(io);
    "WaterTreatmentFlowRateBroadcast.get_num_broadcasters" => |io, t, a| treatment::get_num_broadcasters(io);
}

/// A console command's `arg` (its FullString; the scenarios pass one plain value).
fn console(a: Args<'_>) -> &str {
    a.get("arg").and_then(Value::as_str).unwrap_or("")
}

/// `ElectricFurnaceIO.GetParentEntity().IsOn()`: the parent oven is a node of the walk (graph
/// `parentEntity.uid`), else none.
pub fn link_parents(io: &mut Io, pre: &[rsf_vectors::Node]) {
    for n in pre.iter().filter(|n| n.ty == "ElectricFurnaceIO") {
        let Some(id) = n.id else { continue };
        let parent = n.v.get("parentEntity.uid").and_then(Value::as_u64).filter(|&p| p != 0);
        let on = parent.and_then(|p| io.nodes.get(&p)).map(|p| p.has(crate::graph::ON));
        cable::set_furnace_parent(io, id, on);
    }
}
