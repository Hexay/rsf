//! DoorManipulator and CustomDoorManipulator (the deployable door controller). `DoorEffect`:
//! 0 Close, 1 Open, 2 Toggle. Door.SetOpen's network update and blockage checks are the host's.

use crate::base;
use crate::graph::{BUSY, Io, ON, OPEN, RESERVED8};
use crate::kind::{CustomDoor, Kind, UNPORTED};
use crate::trace::{int, traced};
use crate::virt;

/// The paired door, `None` when unpaired or destroyed. A door id outside the graph isn't modelled.
fn target(io: &Io, door: Option<u64>) -> Option<u64> {
    let d = door?;
    match io.nodes.get(&d) {
        Some(n) => (!n.destroyed).then_some(d),
        None => std::panic::panic_any(format!("{UNPORTED}door outside the graph")),
    }
}

/// port: DoorManipulator.IOStateChanged
pub fn io_state_changed(io: &mut Io, id: u64, amount: i32, slot: i32) {
    traced(io, "DoorManipulator.IOStateChanged", Some(id), || vec![("inputAmount", int(amount)), ("inputSlot", int(slot))], |io| {
        base::io_state_changed(io, id, amount, slot);
        let action = match &io.n(id).kind {
            Kind::DoorManipulator(d) => d.power_action,
            _ => 0,
        };
        do_action(io, id, action);
    })
}

/// port: DoorManipulator.DoAction — with a paired door; finding one (a physics query) is the
/// host's, as is the busy door's 1 s retry (invoke `<DoAction>b__0`).
pub fn do_action(io: &mut Io, id: u64, action: i32) {
    traced(io, "DoorManipulator.DoAction", Some(id), || vec![("action", int(action))], |io| {
        let powered = io.n(id).has(RESERVED8);
        let (door, toggle) = match &io.n(id).kind {
            Kind::DoorManipulator(d) => (d.target_door.filter(|t| io.nodes.contains_key(t)), d.toggle),
            _ => (None, true),
        };
        let Some(door) = door else { return };
        let d = io.n(door);
        if d.has(BUSY) {
            io.invoke_in(id, "<DoAction>b__0", 1.0);
            return;
        }
        let open = d.has(OPEN);
        let mut set_toggle = None;
        let target = match action {
            1 => Some(powered),
            0 => Some(!powered),
            2 if powered && toggle => {
                set_toggle = Some(false);
                Some(!open)
            }
            2 if !toggle => {
                set_toggle = Some(true);
                None
            }
            _ => None,
        };
        if let Some(t) = target
            && t != open
        {
            io.m(door).set(OPEN, t);
        }
        if let (Some(t), Kind::DoorManipulator(d)) = (set_toggle, &mut io.m(id).kind) {
            d.toggle = t;
        }
    })
}

fn custom(io: &mut Io, id: u64) -> &mut CustomDoor {
    match &mut io.m(id).kind {
        Kind::CustomDoor(c) => c,
        k => panic!("{k:?} is not a CustomDoorManipulator"),
    }
}

/// port: CustomDoorManipulator.UpdateHasPower
pub fn custom_update_has_power(io: &mut Io, id: u64, amount: i32, slot: i32) {
    traced(io, "CustomDoorManipulator.UpdateHasPower", Some(id), || vec![("inputAmount", int(amount)), ("inputSlot", int(slot))], |io| {
        if slot == 0 {
            base::update_has_power(io, id, amount, slot);
        }
    })
}

/// port: CustomDoorManipulator.IOStateChanged — an empty override.
pub fn custom_io_state_changed(io: &mut Io, id: u64, amount: i32, slot: i32) {
    traced(io, "CustomDoorManipulator.IOStateChanged", Some(id), || vec![("inputAmount", int(amount)), ("inputSlot", int(slot))], |_| {})
}

/// port: CustomDoorManipulator.WantsPower
pub fn custom_wants_power(io: &mut Io, id: u64, input: i32) -> bool {
    traced(io, "CustomDoorManipulator.WantsPower", Some(id), || vec![("inputIndex", int(input))], |_| input == 0)
}

/// port: CustomDoorManipulator.UpdateFromInput — slot 0 powers, 1 opens, 2 closes.
pub fn custom_update_from_input(io: &mut Io, id: u64, amount: i32, slot: i32) {
    traced(io, "CustomDoorManipulator.UpdateFromInput", Some(id), || vec![("inputAmount", int(amount)), ("inputSlot", int(slot))], |io| {
        if slot == 0 {
            let was = io.n(id).has(RESERVED8);
            base::update_from_input(io, id, amount, slot);
            if amount == 0 && was && custom(io, id).input_open_amount == 0 {
                custom_do_action(io, id, 0);
            } else if amount > 0 && !was {
                let close = power_at_input(io, id, 2);
                custom(io, id).input_close_amount = close;
                custom_do_action(io, id, if close == 0 { 1 } else { 0 });
            }
        }
        let c = custom(io, id).clone();
        let powered = io.n(id).has(RESERVED8);
        if slot == 1 && c.input_open_amount != amount {
            if amount > 0 && powered {
                custom_do_action(io, id, 1);
            }
            custom(io, id).input_open_amount = amount;
        } else if slot == 2 && c.input_close_amount != amount {
            if amount > 0 && powered {
                custom_do_action(io, id, 0);
            }
            custom(io, id).input_close_amount = amount;
        }
    })
}

/// port: CustomDoorManipulator.GetPowerAtInput
fn power_at_input(io: &mut Io, id: u64, slot: usize) -> i32 {
    let Some(up) = io.connected(id, slot, true) else { return 0 };
    let to = io.n(id).inputs[slot].connected_to_slot;
    virt::get_passthrough_amount(io, up, to)
}

/// port: CustomDoorManipulator.DoAction — a busy door retries in 1 s (`DoDelayedAction`).
pub fn custom_do_action(io: &mut Io, id: u64, action: i32) {
    traced(io, "CustomDoorManipulator.DoAction", Some(id), || vec![("action", int(action))], |io| {
        let door = custom(io, id).target_door;
        let Some(door) = target(io, door) else {
            set_target_door(io, id, None);
            return;
        };
        if io.n(door).has(BUSY) {
            custom(io, id).delayed_action = action;
            io.invoke_in(id, "DoDelayedAction", 1.0);
            return;
        }
        match action {
            1 => io.m(door).set(OPEN, true),
            0 => io.m(door).set(OPEN, false),
            _ => {}
        }
    })
}

/// port: CustomDoorManipulator.SetTargetDoor
fn set_target_door(io: &mut Io, id: u64, door: Option<u64>) {
    custom(io, id).target_door = door;
    io.m(id).set(ON, door.is_some());
}
