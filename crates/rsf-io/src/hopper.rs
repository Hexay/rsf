//! Hopper's IO side: Power In (input 0) sets Reserved8 and its energy; while powered, `QueueScan`
//! repeats every 0.5 s (the host queues its `RunJob`, the item scan). Its industrial storage is
//! the parent box's inventory (host). `DebugMode` is false on the only prefab.

use crate::graph::{Io, RESERVED1, RESERVED3, RESERVED4, RESERVED8, Send};
use crate::trace::{int, traced};

/// Invoke and host request: `IndustrialEntity.Queue.Add(this)`.
pub const QUEUE_SCAN: &str = "QueueScan";
pub const QUEUE_SCAN_METHOD: &str = "Hopper.QueueScan";
/// `Hopper.MovingItems`.
pub const MOVING_ITEMS: i32 = RESERVED1;
/// `Hopper.BarrelMount` / `StandardMount`.
pub const BARREL_MOUNT: i32 = RESERVED3;
pub const STANDARD_MOUNT: i32 = RESERVED4;
/// port: Hopper.ConsumptionAmount — also DesiredPower's answer, whatever the slot or energy.
pub const CONSUMPTION: i32 = 8;

/// port: Hopper.IOStateChanged
pub fn io_state_changed(io: &mut Io, id: u64, amount: i32, slot: i32) {
    traced(io, "Hopper.IOStateChanged", Some(id), || vec![("inputAmount", int(amount)), ("inputSlot", int(slot))], |io| {
        crate::base::io_state_changed(io, id, amount, slot);
        if slot == 0 {
            let powered = amount >= CONSUMPTION;
            io.flags_scope(id, Some(Send::Update), |io| io.m(id).set(RESERVED8, powered));
            let n = io.m(id);
            n.current_energy = amount;
            n.ensure_outputs_updated = true;
            crate::base::mark_dirty(io, id);
        }
    })
}

/// port: Hopper.DesiredPower
pub fn desired_power(io: &mut Io, id: u64, input: i32) -> i32 {
    traced(io, "Hopper.DesiredPower", Some(id), || vec![("inputIndex", int(input))], |_| CONSUMPTION)
}

/// port: Hopper.OnFlagsChanged — the scan repeats while Reserved8 is set. The MovingItems work
/// queue half is the host's (`MOVING_ITEMS` never set until the intake is ported).
pub fn on_flags_changed(io: &mut Io, id: u64, old: i32) {
    let next = io.n(id).flags;
    traced(io, "Hopper.OnFlagsChanged", Some(id), || vec![("old", int(old)), ("next", int(next))], |io| {
        let want = io.n(id).has(RESERVED8);
        let invoking = io.is_invoking(id, QUEUE_SCAN);
        if !invoking && want {
            io.invoke_repeating(id, QUEUE_SCAN, 0.5, 0.5);
        } else if invoking && !want {
            io.cancel_invoke(id, QUEUE_SCAN);
        }
    })
}

/// port: Hopper.OnParentChanging — the mount flags from the new parent's `HopperMountType`
/// (`barrel`: a BoxStorage with MountType.Barrel; anything else is Flat).
pub fn on_parent_changing(io: &mut Io, id: u64, barrel: bool) {
    io.flags_scope(id, Some(Send::Update), |io| {
        let n = io.m(id);
        n.set(BARREL_MOUNT, barrel);
        n.set(STANDARD_MOUNT, !barrel);
    });
}
