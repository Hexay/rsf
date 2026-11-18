//! IndustrialStorageAdaptor's IO side: Power In (input 1) is cached and passed through less its
//! own 1 on every output; `IsPowered()` (Reserved8) gates the host's sort requests. Sorting and
//! the sort settings are the host's.

use crate::graph::Io;
use crate::kind::Kind;
use crate::trace::{int, traced};

/// Invoke and host request: `IndustrialStorageAdaptor.SortQueue.Add(this)`.
pub const ADD_TO_QUEUE: &str = "IndustrialStorageAdaptor.AddToQueue";

fn cached(io: &Io, id: u64) -> i32 {
    match &io.n(id).kind {
        Kind::StorageAdaptor { cached_passthrough_power } => *cached_passthrough_power,
        _ => 0,
    }
}

/// port: IndustrialStorageAdaptor.IOStateChanged
pub fn io_state_changed(io: &mut Io, id: u64, amount: i32, slot: i32) {
    traced(io, "IndustrialStorageAdaptor.IOStateChanged", Some(id), || vec![("inputAmount", int(amount)), ("inputSlot", int(slot))], |io| {
        crate::base::io_state_changed(io, id, amount, slot);
        if slot == 1 {
            if let Kind::StorageAdaptor { cached_passthrough_power } = &mut io.m(id).kind {
                *cached_passthrough_power = amount;
            }
            crate::virt::update_has_power(io, id, amount, slot);
            crate::base::mark_dirty_force_update_outputs(io, id);
        }
    })
}

/// port: IndustrialStorageAdaptor.GetCurrentEnergy — also its GetPassthroughAmount.
pub fn get_current_energy(io: &mut Io, id: u64) -> i32 {
    traced(io, "IndustrialStorageAdaptor.GetCurrentEnergy", Some(id), Vec::new, |io| {
        let c = cached(io, id);
        (c - io.n(id).consumption()).max(0).min(c)
    })
}

/// port: IndustrialStorageAdaptor.RequestSort — while powered, (re)starts `AddToQueue` in 1 s;
/// the host skips it while its own sort marks the container dirty (`ignoreRequest`).
pub fn request_sort(io: &mut Io, id: u64) {
    if io.n(id).has(crate::graph::RESERVED8) {
        io.cancel_invoke(id, ADD_TO_QUEUE);
        io.invoke_in(id, ADD_TO_QUEUE, 1.0);
    }
}
