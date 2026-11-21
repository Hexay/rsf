//! RespawnableLootFridge's power side: a `Fridge` (5 W) that closes its looters when it loses
//! power while `Flags_RequiresPowerToOpen` (Reserved10) is set. The loot cycle is the host's.

use crate::base;
use crate::graph::{Io, RESERVED8, RESERVED10};
use crate::trace::{int, traced};

pub const TYPE: &str = "RespawnableLootFridge";

/// The host's `CloseAllLooters` (every player looting it: `EndLooting`).
pub const CLOSE_ALL_LOOTERS: &str = "RespawnableLootFridge.CloseAllLooters";

/// port: RespawnableLootFridge.IOStateChanged
pub fn io_state_changed(io: &mut Io, id: u64, amount: i32, slot: i32) {
    traced(io, "RespawnableLootFridge.IOStateChanged", Some(id), || vec![("inputAmount", int(amount)), ("inputSlot", int(slot))], |io| {
        base::io_state_changed(io, id, amount, slot);
        if !io.n(id).has(RESERVED8) && io.n(id).has(RESERVED10) {
            traced(io, CLOSE_ALL_LOOTERS, Some(id), Vec::new, |io| io.host_invokes.push((id, CLOSE_ALL_LOOTERS)));
        }
    })
}
