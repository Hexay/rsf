//! Elevator (the deployable floor): `UpdateHasPower` replaces IOEntity's — inputs 0/1 call the
//! lift on a rising edge, input 2 powers the shaft (`Reserved8` = `HasPowerInput`, then every
//! linked floor's: the host's `RefreshPowerStatus`).

use crate::graph::{Io, RESERVED3, RESERVED8, Send};
use crate::kind::Kind;
use crate::trace::{int, traced};

/// Host invoke: `Elevator.CallElevator` (its top floor moves the lift here).
pub const CALL_ELEVATOR: &str = "Elevator.CallElevator";
/// Host invoke: `Elevator.RefreshPowerStatus` (Reserved8 over the Elevator-socket links).
pub const REFRESH_POWER_STATUS: &str = "Elevator.RefreshPowerStatus";

/// `Elevator.ConsumptionAmount` / `DesiredPower`.
pub const CONSUMPTION: i32 = 5;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Elevator {
    /// `previousPowerAmount`
    pub previous_power_amount: [i32; 3],
    /// ElevatorStatic (monument shafts).
    pub is_static: bool,
}

/// port: ElevatorStatic.GetPassthroughAmount — 1 while `LiftRecentlyArrived` (Reserved3).
pub fn static_get_passthrough_amount(io: &mut Io, id: u64, slot: i32) -> i32 {
    traced(io, "ElevatorStatic.GetPassthroughAmount", Some(id), || vec![("outputSlot", int(slot))], |io| i32::from(io.n(id).has(RESERVED3)))
}

fn prev(io: &Io, id: u64) -> [i32; 3] {
    match &io.n(id).kind {
        Kind::Elevator(x) => x.previous_power_amount,
        _ => [0; 3],
    }
}

fn set_prev(io: &mut Io, id: u64, slot: usize, amount: i32) {
    if let Some(Kind::Elevator(x)) = io.nodes.get_mut(&id).map(|n| &mut n.kind) {
        x.previous_power_amount[slot] = amount;
    }
}

/// `HasPowerInput()`.
pub fn has_power_input(io: &Io, id: u64) -> bool {
    prev(io, id)[2] >= CONSUMPTION
}

/// port: Elevator.UpdateHasPower — no base call: Reserved8 follows input 2 alone. Gotcha:
/// CallElevator / RefreshPowerStatus run after the IO call (host invokes), not inline.
pub fn update_has_power(io: &mut Io, id: u64, amount: i32, slot: i32) {
    traced(io, "Elevator.UpdateHasPower", Some(id), || vec![("inputAmount", int(amount)), ("inputSlot", int(slot))], |io| {
        let Some(k) = usize::try_from(slot).ok().filter(|&k| k < 3) else { return };
        let p = prev(io, id);
        if amount > 0 && k < 2 && p[k] == 0 {
            io.host_invokes.push((id, CALL_ELEVATOR));
        }
        if k == 2 && p[2] != amount {
            set_prev(io, id, 2, amount);
            let on = has_power_input(io, id);
            io.flags_scope(id, Some(Send::Update), |io| io.m(id).set(RESERVED8, on));
            io.host_invokes.push((id, REFRESH_POWER_STATUS));
        }
        set_prev(io, id, k, amount);
    })
}

/// `Cleanup`'s `previousPowerAmount[2] = 0` (a floor being destroyed).
pub fn clear_shaft_power(io: &mut Io, id: u64) {
    set_prev(io, id, 2, 0);
}
