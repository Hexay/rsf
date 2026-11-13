//! DoorManipulator and CustomDoorManipulator (the deployable door controller). `DoorEffect`:
//! 0 Close, 1 Open, 2 Toggle. Door.SetOpen's network update and blockage checks are the host's.

use crate::base;
use crate::graph::{BUSY, Io, ON, OPEN, RESERVED8, Send};
use crate::kind::{CustomDoor, Kind, UNPORTED};
use crate::trace::{int, traced};
use crate::virt;

/// The paired door, `None` when unpaired or destroyed. A vector's door outside its graph isn't
/// modelled; the host makes every door a node, so there one is gone.
fn target(io: &Io, door: Option<u64>) -> Option<u64> {
    let d = door?;
    match io.nodes.get(&d) {
        Some(n) => (!n.destroyed).then_some(d),
        None if io.trace.is_some() => std::panic::panic_any(format!("{UNPORTED}door outside the graph")),
        None => None,
    }
}

/// `Door.SetOpen`: the flag, `SendNetworkUpdateImmediate`; blockage checks are the host's.
fn set_open(io: &mut Io, door: u64, open: bool) {
    io.m(door).set(OPEN, open);
    io.send(door, Send::Immediate);
}

/// port: DoorManipulator.SetTargetDoor
pub fn set_target_door(io: &mut Io, id: u64, door: Option<u64>) {
    traced(io, "DoorManipulator.SetTargetDoor", Some(id), || vec![("newTargetDoor", door.map_or(serde_json::Value::Null, serde_json::Value::from))], |io| {
        let Kind::DoorManipulator(d) = &mut io.m(id).kind else { return };
        let old = std::mem::replace(&mut d.target_door, door);
        d.entity_ref = door.unwrap_or(0);
        let action = d.power_action;
        io.flags_scope(id, Some(Send::Update), |io| io.m(id).set(ON, door.is_some()));
        if old != door && door.is_some() {
            do_action(io, id, action);
        }
    })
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
        let current = |io: &Io| match &io.n(id).kind {
            Kind::DoorManipulator(d) => (d.target_door, d.toggle),
            _ => (None, true),
        };
        if current(io).0.filter(|t| io.nodes.get(t).is_none_or(|n| !n.destroyed)).is_none() {
            crate::door_pair::do_action_door_missing(io, id);
        }
        let (door, toggle) = current(io);
        let Some(door) = door.filter(|t| io.nodes.get(t).is_none_or(|n| !n.destroyed)) else { return };
        // a vector's door outside its graph
        if !io.nodes.contains_key(&door) {
            return;
        }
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
            set_open(io, door, t);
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
            custom_set_target_door(io, id, None);
            return;
        };
        if io.n(door).has(BUSY) {
            custom(io, id).delayed_action = action;
            io.invoke_in(id, "DoDelayedAction", 1.0);
            return;
        }
        match action {
            1 => set_open(io, door, true),
            0 => set_open(io, door, false),
            _ => {}
        }
    })
}

/// port: CustomDoorManipulator.SetTargetDoor
pub fn custom_set_target_door(io: &mut Io, id: u64, door: Option<u64>) {
    custom(io, id).target_door = door;
    io.flags_scope(id, Some(Send::Update), |io| io.m(id).set(ON, door.is_some()));
}
