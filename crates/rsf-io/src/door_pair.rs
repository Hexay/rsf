//! DoorManipulator pairing: `Init`, `SetupInitialDoorConnection`, `DoActionDoorMissing`.
//! `FindDoor` (Vis.Entities within 1 m) is the host's: answered at once when the answers are
//! known ([`Io::door_finds`]), else requested ([`Io::find_door`]) and the host's
//! `SetTargetDoor` follows.

use crate::doors::set_target_door;
use crate::graph::Io;
use crate::kind::Kind;
use crate::trace::{flag, traced};

fn pair(io: &Io, id: u64) -> (Option<u64>, u64) {
    match &io.n(id).kind {
        Kind::DoorManipulator(d) => (d.target_door, d.entity_ref),
        _ => (None, 0),
    }
}

/// `entityRef.IsValid(serverside)`: a live door node.
fn valid(io: &Io, r: u64) -> bool {
    r != 0 && io.nodes.get(&r).is_some_and(|n| !n.destroyed)
}

/// port: DoorManipulator.FindDoor — `None` outside: the host searches later.
fn find_door(io: &mut Io, id: u64) -> Option<Option<u64>> {
    if io.door_finds.is_none() {
        io.find_door.push(id);
        return None;
    }
    let found = traced(io, "DoorManipulator.FindDoor", Some(id), || vec![("allowLocked", flag(true))], |io| {
        match io.door_finds.as_mut().and_then(|q| q.pop_front()) {
            Some(d) => d,
            None => std::panic::panic_any(format!("{}DoorManipulator.FindDoor not recorded", crate::kind::UNPORTED)),
        }
    });
    Some(found)
}

/// port: DoorManipulator.DoActionDoorMissing
pub fn do_action_door_missing(io: &mut Io, id: u64) {
    traced(io, "DoorManipulator.DoActionDoorMissing", Some(id), Vec::new, |io| {
        if let Some(door) = find_door(io, id) {
            set_target_door(io, id, door);
        }
    })
}

/// port: DoorManipulator.SetupInitialDoorConnection — a saved ref wins; without one, search.
pub fn setup_initial_door_connection(io: &mut Io, id: u64) {
    traced(io, "DoorManipulator.SetupInitialDoorConnection", Some(id), Vec::new, |io| {
        let (target, r) = pair(io, id);
        if target.is_none() && !valid(io, r) {
            if let Some(door) = find_door(io, id) {
                set_target_door(io, id, door);
            }
        }
        let (target, r) = pair(io, id);
        if let (Some(t), false) = (target, valid(io, r))
            && let Kind::DoorManipulator(d) = &mut io.m(id).kind
        {
            d.entity_ref = t;
        }
        let (target, r) = pair(io, id);
        if valid(io, r) && target.is_none() {
            // GetComponent<Door>: null for a ref to anything else
            let door = (io.n(r).ty == "Door").then_some(r);
            set_target_door(io, id, door);
        }
    })
}

/// port: DoorManipulator.Init
pub fn init(io: &mut Io, id: u64) {
    traced(io, "DoorManipulator.Init", Some(id), Vec::new, |io| {
        crate::conn::init(io, id);
        setup_initial_door_connection(io, id);
    })
}
