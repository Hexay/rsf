//! One server frame of IO: `ServerMgr.Update`'s battery discharge queue and `IOEntity.ProcessQueue`,
//! then the IO entities' invokes (`InvokeHandler.LateUpdate`). Budgets are wall time in vanilla;
//! each queue here runs to the end (vanilla's behaviour under RSF_DETERMINISM).

use crate::graph::{Clock, Io};
use crate::kind::Kind;
use crate::{base, battery, doors, gates, monument, switches};

pub fn frame(io: &mut Io, clock: Clock) {
    io.clock = clock;
    let batteries: Vec<u64> = io.discharge.clone();
    for id in batteries {
        if io.nodes.get(&id).is_some_and(|n| !n.destroyed) {
            battery::discharge_run_job(io, id);
        }
    }
    base::process_queue(io);
}

/// `InvokeHandler.LateUpdate` for the IO entities' actions.
pub fn late_update(io: &mut Io, clock: Clock) {
    io.clock = clock;
    io.tick_invokes(&mut run_invoke);
}

/// An invoked action by its vanilla method name.
pub fn run_invoke(io: &mut Io, id: u64, name: &str) {
    match name {
        "MarkDirtyForceUpdateOutputs" => base::mark_dirty_force_update_outputs(io, id),
        "UnBusy" => switches::switch_unbusy(io, id),
        "AdvanceTime" => switches::timer_advance(io, id),
        "AddCharge" => battery::add_charge(io, id),
        "TickUsage" => battery::tick_usage(io, id),
        "UpdateFlags_Delayed" => gates::xor_update_flags(io, id, true),
        "UnpowerTime" => monument::press_unpower_time(io, id),
        "Unpress" => monument::press_unpress(io, id),
        "SetOff" => monument::dummy_set_on(io, id, false),
        "GrantCard" => monument::card_reader_grant_card(io, id),
        "CancelAccess" => monument::card_reader_cancel_access(io, id),
        "<DoAction>b__0" => {
            if let Kind::DoorManipulator(d) = &io.n(id).kind {
                let a = d.power_action;
                doors::do_action(io, id, a);
            }
        }
        "DoDelayedAction" => {
            if let Kind::CustomDoor(c) = &io.n(id).kind {
                let a = c.delayed_action;
                doors::custom_do_action(io, id, a);
            }
        }
        _ => debug_assert!(false, "unknown IO invoke {name}"),
    }
}
