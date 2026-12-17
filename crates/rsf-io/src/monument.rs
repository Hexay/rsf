//! Monument puzzle IO: CardReader, PressButton, DummySwitch, ItemBasedFlowRestrictor (fuse box),
//! OilSwitchBroadcast (receivers: `crate::oil`), PowergridIOAccessPoint, MicrophoneStandIOEntity.
//! Effects and item drops are the host's.

use crate::base::{self, mark_dirty, mark_dirty_force_update_outputs};
use crate::graph::{Io, ON, RESERVED1, RESERVED3, RESERVED8, Send};
use crate::kind::Kind;
use crate::trace::{int, traced};
use crate::virt;

/// `ListHashSet.Remove`: the last member takes the removed one's place.
fn swap_remove(v: &mut Vec<u64>, id: u64) {
    if let Some(i) = v.iter().position(|&x| x == id) {
        v.swap_remove(i);
    }
}

fn on(io: &Io, id: u64) -> bool {
    io.n(id).has(ON)
}

/// port: CardReader.ResetIOState
pub fn card_reader_reset_io_state(io: &mut Io, id: u64) {
    traced(io, "CardReader.ResetIOState", Some(id), Vec::new, |io| {
        base::reset_io_state(io, id);
        io.cancel_invoke(id, "GrantCard");
        io.cancel_invoke(id, "CancelAccess");
        card_reader_cancel_access(io, id);
    })
}

/// port: CardReader.CancelAccess
pub fn card_reader_cancel_access(io: &mut Io, id: u64) {
    traced(io, "CardReader.CancelAccess", Some(id), Vec::new, |io| {
        io.set_flag(id, ON, false);
        mark_dirty(io, id);
    })
}

/// port: CardReader.GrantCard — the effect is the host's.
pub fn card_reader_grant_card(io: &mut Io, id: u64) {
    io.set_flag(id, ON, true);
    mark_dirty(io, id);
    io.effects.push((id, "accessGrantedEffect"));
}

/// port: CardReader.FailCard — the effect is the host's.
pub fn card_reader_fail_card(io: &mut Io, id: u64) {
    io.effects.push((id, "accessDeniedEffect"));
}

/// port: CardReader.GetPassthroughAmount
pub fn card_reader_get_passthrough_amount(io: &mut Io, id: u64, slot: i32) -> i32 {
    traced(io, "CardReader.GetPassthroughAmount", Some(id), || vec![("outputSlot", int(slot))], |io| {
        if on(io, id) { base::get_passthrough_amount(io, id, slot) } else { 0 }
    })
}

/// port: CardReader.IOStateChanged — base only.
pub fn card_reader_io_state_changed(io: &mut Io, id: u64, amount: i32, slot: i32) {
    traced(io, "CardReader.IOStateChanged", Some(id), || vec![("inputAmount", int(amount)), ("inputSlot", int(slot))], |io| {
        base::io_state_changed(io, id, amount, slot)
    })
}

/// port: PressButton.get_actionUnpress — the cached delegate: its invoke key.
pub const UNPRESS: &str = "Unpress";
/// port: PressButton.get_actionUnpowerTime
pub const UNPOWER_TIME: &str = "UnpowerTime";

fn press(io: &Io, id: u64) -> crate::kind::PressButton {
    match &io.n(id).kind {
        Kind::PressButton(p) => p.clone(),
        k => panic!("{k:?} is not a PressButton"),
    }
}

/// port: PressButton.ResetIOState
pub fn press_reset_io_state(io: &mut Io, id: u64) {
    traced(io, "PressButton.ResetIOState", Some(id), Vec::new, |io| {
        base::reset_io_state(io, id);
        io.set_flag(id, ON | RESERVED3, false);
        io.cancel_invoke(id, UNPRESS);
        io.cancel_invoke(id, UNPOWER_TIME);
    })
}

/// port: PressButton.GetPassthroughAmount
pub fn press_get_passthrough_amount(io: &mut Io, id: u64, slot: i32) -> i32 {
    traced(io, "PressButton.GetPassthroughAmount", Some(id), || vec![("outputSlot", int(slot))], |io| {
        if !on(io, id) {
            return 0;
        }
        let p = press(io, id);
        if io.n(id).source_item || p.small_burst {
            if io.n(id).has(RESERVED3) {
                // base.GetPassthroughAmount() with its default slot 0
                return p.press_power_amount.max(base::get_passthrough_amount(io, id, 0));
            }
            return 0;
        }
        base::get_passthrough_amount(io, id, 0)
    })
}

/// port: PressButton.Press
pub fn press_press(io: &mut Io, id: u64) {
    traced(io, "PressButton.Press", Some(id), Vec::new, |io| {
        if on(io, id) {
            return;
        }
        let p = press(io, id);
        io.m(id).set(ON, true);
        io.m(id).set(RESERVED3, true);
        io.invoke_in(id, UNPOWER_TIME, p.press_power_time);
        io.send(id, Send::Immediate);
        mark_dirty(io, id);
        io.invoke_in(id, UNPRESS, p.press_duration);
    })
}

/// port: PressButton.Unpress
pub fn press_unpress(io: &mut Io, id: u64) {
    traced(io, "PressButton.Unpress", Some(id), Vec::new, |io| {
        io.set_flag(id, ON, false);
        mark_dirty(io, id);
    })
}

/// port: PressButton.UnpowerTime
pub fn press_unpower_time(io: &mut Io, id: u64) {
    traced(io, "PressButton.UnpowerTime", Some(id), Vec::new, |io| {
        io.set_flag(id, RESERVED3, false);
        mark_dirty(io, id);
    })
}

/// port: DummySwitch.WantsPower
pub fn dummy_wants_power(io: &mut Io, id: u64, input: i32) -> bool {
    traced(io, "DummySwitch.WantsPower", Some(id), || vec![("inputIndex", int(input))], |io| on(io, id))
}

/// port: DummySwitch.ResetIOState (no base call)
/// port: RFReceiver.ResetIOState
/// port: ElectricSwitch.ResetIOState
pub fn reset_on(io: &mut Io, id: u64, name: &str) {
    traced(io, name, Some(id), Vec::new, |io| io.set_flag(id, ON, false))
}

/// port: DummySwitch.GetPassthroughAmount
pub fn dummy_get_passthrough_amount(io: &mut Io, id: u64, slot: i32) -> i32 {
    traced(io, "DummySwitch.GetPassthroughAmount", Some(id), || vec![("outputSlot", int(slot))], |io| {
        if on(io, id) { virt::get_current_energy(io, id) } else { 0 }
    })
}

/// port: DummySwitch.SetOn
pub fn dummy_set_on(io: &mut Io, id: u64, wants_on: bool) {
    traced(io, "DummySwitch.SetOn", Some(id), || vec![("wantsOn", crate::trace::flag(wants_on))], |io| {
        io.set_flag(id, ON, wants_on);
        mark_dirty(io, id);
        if let Kind::DummySwitch { duration } = io.n(id).kind
            && on(io, id)
            && duration != -1.0
        {
            io.invoke_in(id, "SetOff", duration);
        }
    })
}

/// port: ItemBasedFlowRestrictor.ResetIOState — dropping the fuse is the host's.
pub fn restrictor_reset_io_state(io: &mut Io, id: u64) {
    traced(io, "ItemBasedFlowRestrictor.ResetIOState", Some(id), Vec::new, |io| io.set_flag(id, ON, false))
}

/// port: ItemBasedFlowRestrictor.GetPassthroughAmount
pub fn restrictor_get_passthrough_amount(io: &mut Io, id: u64, slot: i32) -> i32 {
    traced(io, "ItemBasedFlowRestrictor.GetPassthroughAmount", Some(id), || vec![("outputSlot", int(slot))], |io| {
        if io.n(id).has(RESERVED1) { base::get_passthrough_amount(io, id, slot) } else { 0 }
    })
}

/// port: ItemBasedFlowRestrictor.IOStateChanged
pub fn restrictor_io_state_changed(io: &mut Io, id: u64, amount: i32, slot: i32) {
    traced(io, "ItemBasedFlowRestrictor.IOStateChanged", Some(id), || vec![("inputAmount", int(amount)), ("inputSlot", int(slot))], |io| {
        base::io_state_changed(io, id, amount, slot);
        let item = matches!(io.n(id).kind, Kind::FlowRestrictor { has_item: true, .. });
        io.flags_scope(id, Some(Send::Update), |io| {
            let n = io.m(id);
            let powered = n.has(RESERVED8);
            n.set(ON, powered);
            n.set(RESERVED1, item);
            let blocked = n.has(ON) && !n.has(RESERVED1);
            n.set(RESERVED3, blocked);
        })
    })
}

/// port: ItemBasedFlowRestrictor.OnItemAddedOrRemoved — `has`: `HasPassthroughItem()` as the
/// host's inventory now answers it (`PassthroughItemId` is the host's).
pub fn restrictor_on_item_added_or_removed(io: &mut Io, id: u64, has: bool) {
    traced(io, "ItemBasedFlowRestrictor.OnItemAddedOrRemoved", Some(id), Vec::new, |io| {
        if let Kind::FlowRestrictor { has_item, .. } = &mut io.m(id).kind {
            *has_item = has;
        }
        io.flags_scope(id, Some(Send::Update), |io| io.m(id).set(RESERVED1, has));
        base::mark_dirty(io, id);
    })
}

/// port: OilSwitchBroadcast.GetHasPower — clan score and analytics are not ported.
pub fn oil_get_has_power(io: &mut Io, id: u64, amount: i32, slot: i32) -> bool {
    traced(io, "OilSwitchBroadcast.GetHasPower", Some(id), || vec![("inputAmount", int(amount)), ("inputSlot", int(slot))], |io| {
        let has = base::get_has_power(io, id, amount, slot);
        let active = io.world.oil_active.contains(&id);
        let changed = has != active;
        if !has && active {
            swap_remove(&mut io.world.oil_active, id);
        } else if has && !active {
            io.world.oil_active.push(id);
        }
        if changed {
            crate::oil::broadcast(io);
        }
        if changed && has {
            let len = 1200.0 + io.world.oil_production_start_delay;
            for i in 0..io.n(id).inputs.len() {
                if let Some(up) = io.connected(id, i, true)
                    && let Kind::Timer(t) = &mut io.m(up).kind
                {
                    t.timer_length = len;
                }
            }
        }
        has
    })
}

/// port: OilSwitchBroadcast.ResetIOState
pub fn oil_reset_io_state(io: &mut Io, id: u64) {
    traced(io, "OilSwitchBroadcast.ResetIOState", Some(id), Vec::new, |io| {
        base::reset_io_state(io, id);
        swap_remove(&mut io.world.oil_active, id);
    })
}

/// port: PowergridIOAccessPoint.GetCurrentEnergy → PowergridManager.Server_GetCurrentPowerlineEnergy
pub fn access_get_current_energy(io: &mut Io, id: u64) -> i32 {
    traced(io, "PowergridIOAccessPoint.GetCurrentEnergy", Some(id), Vec::new, |io| io.world.powerline_energy)
}

/// port: PowergridIOAccessPoint.CalculateCurrentEnergy
pub fn access_calculate_current_energy(io: &mut Io, id: u64, amount: i32, slot: i32) -> i32 {
    traced(io, "PowergridIOAccessPoint.CalculateCurrentEnergy", Some(id), || vec![("inputAmount", int(amount)), ("inputSlot", int(slot))], |io| {
        access_get_current_energy(io, id)
    })
}

/// port: PowergridIOAccessPoint.GetHasPower
pub fn access_get_has_power(io: &mut Io, id: u64, amount: i32, slot: i32) -> bool {
    traced(io, "PowergridIOAccessPoint.GetHasPower", Some(id), || vec![("inputAmount", int(amount)), ("inputSlot", int(slot))], |io| {
        io.conv.powergrid() && io.n(id).current_energy > 0
    })
}

/// port: PowergridIOAccessPoint.Server_OnPowergridStageChanged
pub fn access_stage_changed(io: &mut Io, id: u64, stage: i32) {
    if let Kind::PowergridAccess { current_powergrid_stage } = &mut io.m(id).kind {
        *current_powergrid_stage = stage;
    }
    let e = access_get_current_energy(io, id);
    io.m(id).current_energy = e;
    mark_dirty_force_update_outputs(io, id);
    io.flags_scope(id, Some(Send::Flags), |io| io.m(id).set(RESERVED8, e > 0));
}

fn mic(io: &Io, id: u64) -> (i32, bool) {
    match io.n(id).kind {
        Kind::Microphone { power_cost, is_static } => (power_cost, is_static),
        _ => (0, false),
    }
}

/// port: MicrophoneStandIOEntity.DesiredPower
pub fn mic_desired_power(io: &mut Io, id: u64, input: i32) -> i32 {
    traced(io, "MicrophoneStandIOEntity.DesiredPower", Some(id), || vec![("inputIndex", int(input))], |io| mic(io, id).0)
}

/// port: MicrophoneStandIOEntity.CalculateCurrentEnergy
pub fn mic_calculate_current_energy(io: &mut Io, id: u64, amount: i32, slot: i32) -> i32 {
    traced(io, "MicrophoneStandIOEntity.CalculateCurrentEnergy", Some(id), || vec![("inputAmount", int(amount)), ("inputSlot", int(slot))], |io| {
        if mic(io, id).1 { 100 } else { base::calculate_current_energy(io, id, amount, slot) }
    })
}

/// port: MicrophoneStandIOEntity.GetPassthroughAmount
pub fn mic_get_passthrough_amount(io: &mut Io, id: u64, slot: i32) -> i32 {
    traced(io, "MicrophoneStandIOEntity.GetPassthroughAmount", Some(id), || vec![("outputSlot", int(slot))], |io| {
        if mic(io, id).1 { 100 } else { base::get_passthrough_amount(io, id, slot) }
    })
}
