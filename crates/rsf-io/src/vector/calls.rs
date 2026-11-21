//! Vanilla `Type.Method` → the port, called with the vector's recorded arguments.

use serde_json::{Map, Value};

use crate::graph::{Io, QueueType};
use crate::trace::ToVal;
use crate::{base, battery, catcher, conn, detector, dividers, doors, gates, gearbox, kinetic, lights, liquid, liquid_drain, liquid_push, logic, monument, pump, rf, sprinkler, switches, turret, virt, windmill};

pub(super) type Args<'a> = &'a Map<String, Value>;
pub type Call = fn(&mut Io, Option<u64>, Args) -> Result<Option<Value>, String>;

pub(super) fn this(ent: Option<u64>, io: &Io) -> Result<u64, String> {
    ent.filter(|e| io.nodes.contains_key(e)).ok_or_else(|| "no `this` node".to_string())
}

pub(super) fn int(a: Args, k: &str) -> Result<i32, String> {
    a.get(k).and_then(Value::as_i64).map(|x| x as i32).ok_or(format!("arg {k}"))
}

pub(super) fn boolean(a: Args, k: &str) -> Result<bool, String> {
    a.get(k).and_then(Value::as_bool).ok_or(format!("arg {k}"))
}

pub(super) fn real(a: Args, k: &str) -> Result<f32, String> {
    a.get(k).and_then(rsf_vectors::format::f32_of).ok_or(format!("arg {k}"))
}

fn id(a: Args, k: &str) -> Result<u64, String> {
    a.get(k).and_then(Value::as_u64).ok_or(format!("arg {k}"))
}

macro_rules! table {
    ($($name:literal => |$io:ident, $t:ident, $a:ident| $body:expr;)*) => {
        pub fn get(f: &str) -> Option<Call> {
            Some(match f {
                $($name => {
                    fn call($io: &mut Io, ent: Option<u64>, $a: Args) -> Result<Option<Value>, String> {
                        let $t = this(ent, $io);
                        let _ = &$t;
                        let _ = &$a;
                        Ok(ToVal::to_val(&$body))
                    }
                    call
                })*
                _ => return None,
            })
        }
    };
}
pub(super) use table;

fn queue(a: Args) -> Result<QueueType, String> {
    QueueType::from_i64(int(a, "type")? as i64).ok_or("queue type".into())
}

table! {
    "IOEntity.UpdateFromInput" => |io, t, a| base::update_from_input(io, t?, int(a, "inputAmount")?, int(a, "inputSlot")?);
    "IOEntity.UpdateOutputs" => |io, t, a| base::update_outputs(io, t?);
    "IOEntity.UpdateHasPower" => |io, t, a| base::update_has_power(io, t?, int(a, "inputAmount")?, int(a, "inputSlot")?);
    "IOEntity.GetHasPower" => |io, t, a| base::get_has_power(io, t?, int(a, "inputAmount")?, int(a, "inputSlot")?);
    "IOEntity.IOStateChanged" => |io, t, a| base::io_state_changed(io, t?, int(a, "inputAmount")?, int(a, "inputSlot")?);
    "IOEntity.MarkDirty" => |io, t, a| base::mark_dirty(io, t?);
    "IOEntity.MarkDirtyForceUpdateOutputs" => |io, t, a| base::mark_dirty_force_update_outputs(io, t?);
    "IOEntity.TouchInternal" => |io, t, a| base::touch_internal(io, t?);
    "IOEntity.ShouldUpdateOutputs" => |io, t, a| base::should_update_outputs(io, t?);
    "IOEntity.SendChangedToRoot" => |io, t, a| base::send_changed_to_root(io, t?, boolean(a, "forceUpdate")?);
    "IOEntity.OnCircuitChanged" => |io, t, a| base::on_circuit_changed(io, t?, boolean(a, "forceUpdate")?);
    "IOEntity.UpdateUsedOutputs" => |io, t, a| base::update_used_outputs(io, t?);
    "IOEntity.GetPassthroughAmount" => |io, t, a| base::get_passthrough_amount(io, t?, int(a, "outputSlot")?);
    "IOEntity.GetCurrentEnergy" => |io, t, a| base::get_current_energy(io, t?);
    "IOEntity.CalculateCurrentEnergy" => |io, t, a| base::calculate_current_energy(io, t?, int(a, "inputAmount")?, int(a, "inputSlot")?);
    "IOEntity.DesiredPower" => |io, t, a| base::desired_power(io, t?, int(a, "inputIndex")?);
    "IOEntity.IsFlickering" => |io, t, a| base::is_flickering(io, t?);
    "IOEntity.ProcessQueue" => |io, t, a| base::process_queue(io);
    "IOEntity.GetFrameBudgetForQueue" => |io, t, a| base::get_frame_budget_for_queue(io, queue(a)?);
    "IOEntity.Init" => |io, t, a| conn::init(io, t?);
    "IOEntity.ConnectTo" => |io, t, a| conn::connect_to(io, t?, id(a, "entity")?, int(a, "outputIndex")?, int(a, "inputIndex")?);
    "IOEntity.Disconnect" => |io, t, a| conn::disconnect(io, t?, int(a, "index")?, boolean(a, "isInput")?);
    "IOEntity.ClearConnections" => |io, t, a| conn::clear_connections(io, t?);
    "IOEntity.IsConnectedTo" => |io, t, a| conn::is_connected_to(io, t?, id(a, "entity")?, a.get("slot").and_then(Value::as_i64).map(|s| s as i32), int(a, "depth")?, boolean(a, "defaultReturn")?);
    "ANDSwitch.UpdateFromInput" => |io, t, a| gates::and_update_from_input(io, t?, int(a, "inputAmount")?, int(a, "slot")?);
    "ORSwitch.UpdateFromInput" => |io, t, a| gates::or_update_from_input(io, t?, int(a, "inputAmount")?, int(a, "slot")?);
    "XORSwitch.UpdateFromInput" => |io, t, a| gates::xor_update_from_input(io, t?, int(a, "inputAmount")?, int(a, "slot")?);
    "XORSwitch.UpdateFlags" => |io, t, a| gates::xor_update_flags(io, t?, boolean(a, "networkUpdate")?);
    "ElectricalCombiner.UpdateFromInput" => |io, t, a| gates::combiner_update_from_input(io, t?, int(a, "inputAmount")?, int(a, "slot")?);
    "ElectricalBlocker.UpdateFromInput" => |io, t, a| gates::blocker_update_from_input(io, t?, int(a, "inputAmount")?, int(a, "inputSlot")?);
    "ElectricalBlocker.UpdateBlocked" => |io, t, a| gates::blocker_update_blocked(io, t?);
    "ANDSwitch.UpdateHasPower" => |io, t, a| gates::update_has_power(io, t?, int(a, "inputAmount")?, int(a, "inputSlot")?);
    "ORSwitch.UpdateHasPower" => |io, t, a| gates::update_has_power(io, t?, int(a, "inputAmount")?, int(a, "inputSlot")?);
    "XORSwitch.UpdateHasPower" => |io, t, a| gates::update_has_power(io, t?, int(a, "inputAmount")?, int(a, "inputSlot")?);
    "ElectricalCombiner.UpdateHasPower" => |io, t, a| gates::update_has_power(io, t?, int(a, "inputAmount")?, int(a, "inputSlot")?);
    "ElectricalBlocker.UpdateHasPower" => |io, t, a| gates::update_has_power(io, t?, int(a, "inputAmount")?, int(a, "inputSlot")?);
    "ORSwitch.IOStateChanged" => |io, t, a| gates::io_state_changed(io, t?, int(a, "inputAmount")?, int(a, "inputSlot")?);
    "XORSwitch.IOStateChanged" => |io, t, a| gates::io_state_changed(io, t?, int(a, "inputAmount")?, int(a, "inputSlot")?);
    "ElectricalBlocker.IOStateChanged" => |io, t, a| gates::io_state_changed(io, t?, int(a, "inputAmount")?, int(a, "inputSlot")?);
    "ANDSwitch.WantsPower" => |io, t, a| gates::wants_power(io, t?, int(a, "inputIndex")?);
    "ORSwitch.WantsPower" => |io, t, a| gates::wants_power(io, t?, int(a, "inputIndex")?);
    "XORSwitch.WantsPower" => |io, t, a| gates::wants_power(io, t?, int(a, "inputIndex")?);
    "ElectricalBlocker.WantsPower" => |io, t, a| gates::wants_power(io, t?, int(a, "inputIndex")?);
    "RANDSwitch.UpdateFromInput" => |io, t, a| logic::rand_update_from_input(io, t?, int(a, "inputAmount")?, int(a, "inputSlot")?);
    "RANDSwitch.UpdateBlocked" => |io, t, a| logic::rand_update_blocked(io, t?);
    "RANDSwitch.RandomRoll" => |io, t, a| logic::random_roll(io, t?);
    "RANDSwitch.GetPassthroughAmount" => |io, t, a| logic::rand_get_passthrough_amount(io, t?, int(a, "outputSlot")?);
    "RANDSwitch.WantsPower" => |io, t, a| logic::rand_wants_power(io, t?, int(a, "inputIndex")?);
    "ElectricalDFlipFlop.UpdateFromInput" => |io, t, a| logic::ff_update_from_input(io, t?, int(a, "inputAmount")?, int(a, "inputSlot")?);
    "ElectricalDFlipFlop.UpdateHasPower" => |io, t, a| logic::update_has_power_slot0(io, t?, int(a, "inputAmount")?, int(a, "inputSlot")?);
    "ElectricalDFlipFlop.UpdateState" => |io, t, a| logic::ff_update_state(io, t?);
    "ElectricalDFlipFlop.GetDesiredState" => |io, t, a| logic::desired_state(io, t?);
    "ElectricalDFlipFlop.UpdateOutputs" => |io, t, a| logic::ff_update_outputs(io, t?);
    "ElectricalDFlipFlop.GetPassthroughAmount" => |io, t, a| logic::ff_get_passthrough_amount(io, t?, int(a, "outputSlot")?);
    "ElectricalDFlipFlop.WantsPower" => |io, t, a| virt::wants_power(io, t?, int(a, "inputIndex")?);
    "PowerCounter.UpdateFromInput" => |io, t, a| logic::counter_update_from_input(io, t?, int(a, "inputAmount")?, int(a, "inputSlot")?);
    "PowerCounter.UpdateHasPower" => |io, t, a| logic::update_has_power_slot0(io, t?, int(a, "inputAmount")?, int(a, "inputSlot")?);
    "PowerCounter.GetPassthroughAmount" => |io, t, a| logic::counter_get_passthrough_amount(io, t?, int(a, "outputSlot")?);
    "PowerCounter.WantsPower" => |io, t, a| logic::counter_wants_power(io, t?, int(a, "inputIndex")?);
    "SolarPanel.GetPassthroughAmount" => |io, t, a| crate::solar::get_passthrough_amount(io, t?, int(a, "outputSlot")?);
    "ElectricWaterWheel.GetPassthroughAmount" => |io, t, a| crate::wheel::get_passthrough_amount(io, t?, int(a, "outputSlot")?);
    "ANDSwitch.GetPassthroughAmount" => |io, t, a| gates::get_passthrough_amount(io, t?, int(a, "outputSlot")?);
    "ORSwitch.GetPassthroughAmount" => |io, t, a| gates::get_passthrough_amount(io, t?, int(a, "outputSlot")?);
    "XORSwitch.GetPassthroughAmount" => |io, t, a| gates::get_passthrough_amount(io, t?, int(a, "outputSlot")?);
    "ElectricalCombiner.GetPassthroughAmount" => |io, t, a| gates::get_passthrough_amount(io, t?, int(a, "outputSlot")?);
    "ElectricalBlocker.GetPassthroughAmount" => |io, t, a| gates::get_passthrough_amount(io, t?, int(a, "outputSlot")?);
    "Splitter.GetPassthroughAmount" => |io, t, a| dividers::splitter_get_passthrough_amount(io, t?, int(a, "outputSlot")?);
    "Splitter.OnCircuitChanged" => |io, t, a| dividers::splitter_on_circuit_changed(io, t?, boolean(a, "forceUpdate")?);
    "ElectricalBranch.GetPassthroughAmount" => |io, t, a| dividers::branch_get_passthrough_amount(io, t?, int(a, "outputSlot")?);
    "ElectricalBranch.SetBranchOffPower" => |io, t, a| dividers::branch_set_branch_off_power(io, t?, int(a, "power")?);
    "ElectricBattery.GetCurrentEnergy" => |io, t, a| battery::get_current_energy(io, t?);
    "ElectricBattery.GetPassthroughAmount" => |io, t, a| battery::get_passthrough_amount(io, t?, int(a, "outputSlot")?);
    "ElectricBattery.WantsPower" => |io, t, a| battery::wants_power(io, t?, int(a, "inputIndex")?);
    "ElectricBattery.DesiredPower" => |io, t, a| battery::desired_power(io, t?, int(a, "inputIndex")?);
    "ElectricBattery.IOStateChanged" => |io, t, a| battery::io_state_changed(io, t?, int(a, "inputAmount")?, int(a, "inputSlot")?);
    "RespawnableLootFridge.IOStateChanged" => |io, t, a| crate::fridge::io_state_changed(io, t?, int(a, "inputAmount")?, int(a, "inputSlot")?);
    "ElectricBattery.OnCircuitChanged" => |io, t, a| battery::on_circuit_changed(io, t?, boolean(a, "forceUpdate")?);
    "ElectricBattery.GetDrain" => |io, t, a| battery::get_drain(io, t?);
    "ElectricBattery.CheckDischarge" => |io, t, a| battery::check_discharge(io, t?);
    "ElectricBattery.SetPassthroughOn" => |io, t, a| battery::set_passthrough_on(io, t?, boolean(a, "wantsOn")?);
    "ElectricBattery.TickUsage" => |io, t, a| battery::tick_usage(io, t?);
    "ElectricBattery.ChargeChanged" => |io, t, a| battery::charge_changed(io, t?, real(a, "oldCharge")?);
    "ElectricBattery.SetCharge" => |io, t, a| battery::set_charge(io, t?, real(a, "charge")?);
    "ElectricBattery.AddCharge" => |io, t, a| battery::add_charge(io, t?);
    "ElectricSwitch.WantsPower" => |io, t, a| switches::switch_wants_power(io, t?, int(a, "inputIndex")?);
    "ElectricSwitch.GetPassthroughAmount" => |io, t, a| switches::switch_get_passthrough_amount(io, t?, int(a, "outputSlot")?);
    "ElectricSwitch.CalculateCurrentEnergy" => |io, t, a| switches::switch_calculate_current_energy(io, t?, int(a, "inputAmount")?, int(a, "inputSlot")?);
    "ElectricSwitch.UpdateHasPower" => |io, t, a| switches::switch_update_has_power(io, t?, int(a, "inputAmount")?, int(a, "inputSlot")?);
    "ElectricSwitch.SetSwitch" => |io, t, a| switches::switch_set_switch(io, t?, boolean(a, "state")?);
    "TimerSwitch.WantsPassthroughPower" => |io, t, a| switches::timer_wants_passthrough_power(io, t?);
    "TimerSwitch.GetPassthroughAmount" => |io, t, a| switches::timer_get_passthrough_amount(io, t?, int(a, "outputSlot")?);
    "TimerSwitch.WantsPower" => |io, t, a| switches::timer_wants_power(io, t?, int(a, "inputIndex")?);
    "TimerSwitch.UpdateHasPower" => |io, t, a| switches::timer_update_has_power(io, t?, int(a, "inputAmount")?, int(a, "inputSlot")?);
    "TimerSwitch.UpdateFromInput" => |io, t, a| switches::timer_update_from_input(io, t?, int(a, "inputAmount")?, int(a, "inputSlot")?);
    "TimerSwitch.SwitchPressed" => |io, t, a| switches::timer_switch_pressed(io, t?);
    "TimerSwitch.AdvanceTime" => |io, t, a| switches::timer_advance(io, t?);
    "TimerSwitch.StartTimer" => |io, t, a| switches::timer_start(io, t?);
    "TimerSwitch.EndTimer" => |io, t, a| switches::timer_end(io, t?);
    "ElectricGenerator.GetCurrentEnergy" => |io, t, a| switches::generator_get_current_energy(io, t?);
    "ElectricGenerator.CalculateCurrentEnergy" => |io, t, a| switches::generator_calculate_current_energy(io, t?, int(a, "inputAmount")?, int(a, "inputSlot")?);
    "ElectricGenerator.GetHasPower" => |io, t, a| switches::generator_get_has_power(io, t?, int(a, "inputAmount")?, int(a, "inputSlot")?);
    "ElectricGenerator.GetPassthroughAmount" => |io, t, a| switches::generator_get_passthrough_amount(io, t?, int(a, "outputSlot")?);
    "ElectricGenerator.UpdateOutputs" => |io, t, a| switches::generator_update_outputs(io, t?);
    "DoorManipulator.IOStateChanged" => |io, t, a| doors::io_state_changed(io, t?, int(a, "inputAmount")?, int(a, "inputSlot")?);
    "DoorManipulator.DoAction" => |io, t, a| doors::do_action(io, t?, int(a, "action")?);
    "DoorManipulator.SetTargetDoor" => |io, t, a| doors::set_target_door(io, t?, a.get("newTargetDoor").and_then(Value::as_u64));
    "DoorManipulator.DoActionDoorMissing" => |io, t, a| crate::door_pair::do_action_door_missing(io, t?);
    "DoorManipulator.SetupInitialDoorConnection" => |io, t, a| crate::door_pair::setup_initial_door_connection(io, t?);
    "DoorManipulator.Init" => |io, t, a| crate::door_pair::init(io, t?);
    "CustomDoorManipulator.UpdateFromInput" => |io, t, a| doors::custom_update_from_input(io, t?, int(a, "inputAmount")?, int(a, "inputSlot")?);
    "CustomDoorManipulator.UpdateHasPower" => |io, t, a| doors::custom_update_has_power(io, t?, int(a, "inputAmount")?, int(a, "inputSlot")?);
    "CustomDoorManipulator.IOStateChanged" => |io, t, a| doors::custom_io_state_changed(io, t?, int(a, "inputAmount")?, int(a, "inputSlot")?);
    "CustomDoorManipulator.WantsPower" => |io, t, a| doors::custom_wants_power(io, t?, int(a, "inputIndex")?);
    "CustomDoorManipulator.DoAction" => |io, t, a| doors::custom_do_action(io, t?, int(a, "action")?);
    "IOEntity.ResetIOState" => |io, t, a| base::reset_io_state(io, t?);
    "ElectricSwitch.ResetIOState" => |io, t, a| switches::switch_reset_io_state(io, t?);
    "TimerSwitch.ResetIOState" => |io, t, a| switches::timer_reset_io_state(io, t?);
    "SimpleLight.ResetIOState" => |io, t, a| lights::reset_io_state(io, t?);
    "CardReader.ResetIOState" => |io, t, a| monument::card_reader_reset_io_state(io, t?);
    "CardReader.GetPassthroughAmount" => |io, t, a| monument::card_reader_get_passthrough_amount(io, t?, int(a, "outputSlot")?);
    "CardReader.IOStateChanged" => |io, t, a| monument::card_reader_io_state_changed(io, t?, int(a, "inputAmount")?, int(a, "inputSlot")?);
    "PressButton.ResetIOState" => |io, t, a| monument::press_reset_io_state(io, t?);
    "PressButton.GetPassthroughAmount" => |io, t, a| monument::press_get_passthrough_amount(io, t?, int(a, "outputSlot")?);
    "DummySwitch.WantsPower" => |io, t, a| monument::dummy_wants_power(io, t?, int(a, "inputIndex")?);
    "DummySwitch.ResetIOState" => |io, t, a| monument::reset_on(io, t?, "DummySwitch.ResetIOState");
    "DummySwitch.GetPassthroughAmount" => |io, t, a| monument::dummy_get_passthrough_amount(io, t?, int(a, "outputSlot")?);
    "ItemBasedFlowRestrictor.ResetIOState" => |io, t, a| monument::restrictor_reset_io_state(io, t?);
    "ItemBasedFlowRestrictor.GetPassthroughAmount" => |io, t, a| monument::restrictor_get_passthrough_amount(io, t?, int(a, "outputSlot")?);
    "ItemBasedFlowRestrictor.IOStateChanged" => |io, t, a| monument::restrictor_io_state_changed(io, t?, int(a, "inputAmount")?, int(a, "inputSlot")?);
    "OilSwitchBroadcast.GetHasPower" => |io, t, a| monument::oil_get_has_power(io, t?, int(a, "inputAmount")?, int(a, "inputSlot")?);
    "OilSwitchBroadcast.ResetIOState" => |io, t, a| monument::oil_reset_io_state(io, t?);
    "PowergridIOAccessPoint.GetCurrentEnergy" => |io, t, a| monument::access_get_current_energy(io, t?);
    "PowergridIOAccessPoint.CalculateCurrentEnergy" => |io, t, a| monument::access_calculate_current_energy(io, t?, int(a, "inputAmount")?, int(a, "inputSlot")?);
    "PowergridIOAccessPoint.GetHasPower" => |io, t, a| monument::access_get_has_power(io, t?, int(a, "inputAmount")?, int(a, "inputSlot")?);
    "MicrophoneStandIOEntity.DesiredPower" => |io, t, a| monument::mic_desired_power(io, t?, int(a, "inputIndex")?);
    "MicrophoneStandIOEntity.CalculateCurrentEnergy" => |io, t, a| monument::mic_calculate_current_energy(io, t?, int(a, "inputAmount")?, int(a, "inputSlot")?);
    "MicrophoneStandIOEntity.GetPassthroughAmount" => |io, t, a| monument::mic_get_passthrough_amount(io, t?, int(a, "outputSlot")?);
    "RFBroadcaster.UpdateFromInput" => |io, t, a| rf::broadcaster_update_from_input(io, t?, int(a, "inputAmount")?, int(a, "inputSlot")?);
    "RFReceiver.UpdateFromInput" => |io, t, a| rf::receiver_update_from_input(io, t?, int(a, "inputAmount")?, int(a, "inputSlot")?);
    "RFBroadcaster.SetFrequency" => |io, t, a| rf::set_frequency(io, t?, int(a, "freq")?);
    "RFReceiver.SetFrequency" => |io, t, a| rf::set_frequency(io, t?, int(a, "freq")?);
    "RFReceiver.RFSignalUpdate" => |io, t, a| rf::receiver_signal_update(io, t?, boolean(a, "on")?);
    "RFBroadcaster.StopBroadcasting" => |io, t, a| rf::broadcaster_stop(io, t?);
    "PressButton.Press" => |io, t, a| monument::press_press(io, t?);
    "PressButton.Unpress" => |io, t, a| monument::press_unpress(io, t?);
    "PressButton.UnpowerTime" => |io, t, a| monument::press_unpower_time(io, t?);
    "CardReader.CancelAccess" => |io, t, a| monument::card_reader_cancel_access(io, t?);
    "DummySwitch.SetOn" => |io, t, a| monument::dummy_set_on(io, t?, boolean(a, "wantsOn")?);
    "RFReceiver.GetPassthroughAmount" => |io, t, a| rf::receiver_get_passthrough_amount(io, t?, int(a, "outputSlot")?);
    "SimpleLight.IOStateChanged" => |io, t, a| lights::io_state_changed(io, t?, int(a, "inputAmount")?, int(a, "inputSlot")?);
    "IOEntity.WantsPower" =>|io, t, a| virt::wants_power(io, t?, int(a, "inputIndex")?);
    "IOEntity.WantsPassthroughPower" => |io, t, a| virt::wants_passthrough_power(io, t?);
    "AutoTurret.GetPassthroughAmount" => |io, t, a| turret::get_passthrough_amount(io, t?, int(a, "outputSlot")?);
    "AutoTurret.IOStateChanged" => |io, t, a| turret::io_state_changed(io, t?, int(a, "inputAmount")?, int(a, "inputSlot")?);
    "AutoTurret.InitiateStartup" => |io, t, a| turret::initiate_startup(io, t?);
    "AutoTurret.InitiateShutdown" => |io, t, a| turret::initiate_shutdown(io, t?);
    "AutoTurret.SetIsOnline" => |io, t, a| turret::set_is_online(io, t?, boolean(a, "online")?);
    "AutoTurret.SetPeacekeepermode" => |io, t, a| turret::set_peacekeeper_mode(io, t?, boolean(a, "isOn")?);
    "HBHFSensor.GetPassthroughAmount" => |io, t, a| detector::get_passthrough_amount(io, t?, int(a, "outputSlot")?);
    "HBHFSensor.UpdateHasPower" => |io, t, a| detector::update_has_power(io, t?, int(a, "inputAmount")?, int(a, "inputSlot")?);
    "BaseDetector.OnObjects" => |io, t, a| detector::detector_on_contents(io, t?, "BaseDetector.OnObjects", true);
    "BaseDetector.OnEmpty" => |io, t, a| detector::detector_on_contents(io, t?, "BaseDetector.OnEmpty", false);
    "CeilingLight.RefreshGrowables" => |io, t, a| lights::refresh_growables(io, t?);
    "HBHFSensor.SetRange" => |io, t, a| detector::set_range(io, t?, int(a, "value")?);
    "ElectricWindmill.GetPassthroughAmount" => |io, t, a| windmill::get_passthrough_amount(io, t?, int(a, "outputSlot")?);
    "ElectricWindmill.GetWindSpeedScale" => |io, t, a| windmill::wind_speed_scale(io, t?);
    "ElectricWindmill.GetWindAimDir" => |io, t, a| windmill::wind_aim_dir(io, t?, real(a, "time")?);
    "CeilingLight.IOStateChanged" => |io, t, a| lights::ceiling_io_state_changed(io, t?, int(a, "inputAmount")?, int(a, "inputSlot")?);
    "CeilingLight.MarkRecentlyHit" => |io, t, a| lights::mark_recently_hit(io, t?);
    "CeilingLight.ResetRecentlyHit" => |io, t, a| lights::reset_recently_hit(io, t?);
    "ProgressDoor.IOInput" => |io, t, a| kinetic::progress_io_input(io, t?, int(a, "inputType")?, real(a, "inputAmount")?, int(a, "slot")?);
    "WheelSwitch.IOInput" => |io, t, a| kinetic::wheel_io_input(io, t?, int(a, "inputType")?, real(a, "inputAmount")?, int(a, "slot")?);
    "ProgressDoor.ResetIOState" => |io, t, a| kinetic::progress_reset_io_state(io, t?);
    "WaterTreatmentWaterTank.IOInput" => |io, t, a| crate::tank::io_input(io, t?, int(a, "inputType")?, real(a, "inputAmount")?, int(a, "slot")?);
    "WaterTreatmentWaterTank.TickWaterPressure" => |io, t, a| crate::tank::tick_water_pressure(io, t?);
    "WaterTreatmentFlowRateBroadcast.Refresh" => |io, t, a| crate::treatment::refresh(io);
    "WaterTreatmentWaterTank.ResetIOState" => |io, t, a| crate::tank::reset_io_state(io, t?);
    "WaterTreatmentWaterTank.get_PressureAsPercentage" => |io, t, a| crate::tank::pressure_as_percentage(io, t?);
    "WaterTreatmentWaterTank.GetPassthroughAmount" => |io, t, a| crate::tank::get_passthrough_amount(io, t?, int(a, "outputSlot")?);
    "SlidingProgressDoor.ServerUpdate" => |io, t, a| kinetic::server_update(io, t?);
    "SlidingProgressDoor.UpdateProgress" => |io, t, a| kinetic::update_progress(io, t?);
    "WheelSwitch.SetRotateProgress" => |io, t, a| kinetic::set_rotate_progress(io, t?, real(a, "newValue")?);
    "WheelSwitch.StoppedRotatingCheck" => |io, t, a| kinetic::stopped_rotating_check(io, t?);
    "WheelSwitch.CancelPlayerRotation" => |io, t, a| kinetic::cancel_player_rotation(io, t?);
    "WheelSwitch.Powered" => |io, t, a| kinetic::powered(io, t?);
    "ItemRestrictedWheelSwitch.CancelPlayerRotation" => |io, t, a| gearbox::cancel_player_rotation(io, t?);
    "ItemRestrictedWheelSwitch.SetRotateProgress" => |io, t, a| gearbox::set_rotate_progress(io, t?, real(a, "newValue")?);
    "ItemRestrictedWheelSwitch.DecayMaxPowerOutput" => |io, t, a| gearbox::decay_max_power_output(io, t?);
    "ItemRestrictedWheelSwitch.ResetIOState" => |io, t, a| gearbox::reset_io_state(io, t?);
    "ItemBasedFlowRestrictor.TickDestroyPassthroughItem" => |io, t, a| gearbox::tick_destroy_passthrough_item(io, t?);
    "LiquidContainer.OnItemAddedOrRemoved" => |io, t, a| liquid::on_item_added_or_removed(io, t?, boolean(a, "added")?);
    "LiquidContainer.GetCurrentEnergy" => |io, t, a| liquid::get_current_energy(io, t?);
    "LiquidContainer.HasLiquidItem" => |io, t, a| liquid::has_liquid_item(io, t?);
    "LiquidContainer.GetLiquidCount" => |io, t, a| liquid::get_liquid_count(io, t?);
    "LiquidContainer.CalculateCurrentEnergy" => |io, t, a| liquid::calculate_current_energy(io, t?, int(a, "inputAmount")?, int(a, "inputSlot")?);
    "LiquidContainer.UpdateOutputs" => |io, t, a| liquid::update_outputs(io, t?);
    "LiquidContainer.OnCircuitChanged" => |io, t, a| liquid::on_circuit_changed(io, t?, boolean(a, "forceUpdate")?);
    "LiquidContainer.UpdateDrainAmount" => |io, t, a| liquid_drain::update_drain_amount(io, t?);
    "LiquidContainer.DeductFuel" => |io, t, a| liquid_drain::deduct_fuel(io, t?);
    "LiquidContainer.UpdatePushLiquidTargets" => |io, t, a| liquid_push::update_push_liquid_targets(io, t?);
    "LiquidContainer.PushLiquidThroughOutputs" => |io, t, a| liquid_push::push_liquid_through_outputs(io, t?);
    "WaterCatcher.AddResource" => |io, t, a| catcher::add_resource(io, t?, int(a, "iAmount")?);
    "WaterCatcher.OnOilSwitchToggled" => |io, t, a| crate::oil::on_oil_switch_toggled(io, t?, real(a, "newValue")?);
    "WaterCatcher.UpdateOilWarmUpFlag" => |io, t, a| crate::oil::update_oil_warm_up_flag(io, t?);
    "WaterPump.GetPassthroughAmount" => |io, t, a| pump::get_passthrough_amount(io, t?, int(a, "outputSlot")?);
    "WaterPump.UpdateOutputs" => |io, t, a| pump::update_outputs(io, t?);
    "WaterPump.OnFlagsChanged" => |io, t, a| pump::on_flags_changed(io, t?, int(a, "old")?);
    "Sprinkler.UpdateHasPower" => |io, t, a| sprinkler::update_has_power(io, t?, int(a, "inputAmount")?, int(a, "inputSlot")?);
    "Sprinkler.CalculateCurrentEnergy" => |io, t, a| sprinkler::calculate_current_energy(io, t?, int(a, "inputAmount")?, int(a, "inputSlot")?);
    "Sprinkler.RefreshSprinklerState" => |io, t, a| sprinkler::refresh_sprinkler_state(io, t?, int(a, "availableFlow").ok());
    "Sprinkler.SetFuelType" => |io, t, a| {
        let fuel = a.get("source").and_then(Value::as_u64).and_then(|s| io.nodes.get(&s)).and_then(|n| match &n.kind {
            crate::kind::Kind::Liquid(x) => x.item.as_ref().map(|i| i.short.clone()),
            _ => None,
        });
        sprinkler::set_fuel_type(io, t?, fuel.as_deref(), a.get("source").and_then(Value::as_u64))
    };
    "BiofuelGenerator.ProcessFood" => |io, t, a| match real(a, "elapsed") {
        Ok(e) => crate::biofuel_process::process_food(io, t?, e),
        Err(_) => crate::biofuel_process::process_food_invoke(io, t?),
    };
    "BiofuelGenerator.OutputProcessedFuel" => |io, t, a| crate::biofuel_process::output_processed_fuel(io, t?);
    "BiofuelGenerator.UpdateProcessingProgress" => |io, t, a| crate::biofuel::update_processing_progress(io, t?);
    "BiofuelGenerator.CanProcessFood" => |io, t, a| crate::biofuel::can_process_food(io, t?);
    "BiofuelGenerator.SetStirred" => |io, t, a| crate::biofuel_items::set_stirred(io, t?, boolean(a, "stirred")?);
    "BiofuelGenerator.UpdateStirCharge" => |io, t, a| crate::biofuel_process::update_stir_charge(io, t?);
    "BiofuelGenerator.UpdateHasPower" => |io, t, a| crate::biofuel::update_has_power(io, t?, int(a, "inputAmount")?, int(a, "inputSlot")?);
    "BiofuelGenerator.GetPassthroughAmount" => |io, t, a| crate::biofuel::get_passthrough_amount(io, t?, int(a, "outputSlot")?);
    "BiofuelGenerator.DesiredPower" => |io, t, a| crate::biofuel::desired_power(io, t?, int(a, "inputIndex")?);
    "BiofuelGenerator.PostServerLoad" => |io, t, a| crate::biofuel_items::post_server_load(io, t?);
    "BiofuelGenerator.OnItemAddedOrRemoved" => |io, t, a| super::biofuel::on_item_added_or_removed(io, t?, a, boolean(a, "added")?)?;
    "BiofuelGenerator.OnFoodAdded" => |io, t, a| {
        let t = t?;
        let k = super::biofuel::item_index(io, t, a)?;
        crate::biofuel_items::on_food_added(io, t, k, int(a, "amount")?)
    };
}
