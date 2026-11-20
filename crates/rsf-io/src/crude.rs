//! LiquidContainerCrude (the modular car's 2-module fuel tank): crude oil stacks to 2000 and is
//! locked in place; any other liquid stacks to the prefab's `maxStackSize`. Its `CanAcceptItem`
//! replaces LiquidContainer's.

use crate::graph::Io;
use crate::liquid::{l, lm};
use crate::trace::{flag, traced};

/// `LiquidContainerCrude.MaxStackSizeCrude`.
pub const MAX_STACK_SIZE_CRUDE: i32 = 2000;
/// port: LiquidContainerCrude.get_CrudeItem — the definition, by shortname.
pub const CRUDE: &str = "crude.oil";
/// Host request after a crude item arrived: `item.LockUnlock(true)` on slot 0, and the
/// container's `maxStackSize` mirrored.
pub const LOCK_ITEM: &str = "LiquidContainerCrude.LockItem";
/// Host request: the container's `maxStackSize` mirrored.
pub const SYNC_STACK: &str = "LiquidContainerCrude.SyncStack";

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Crude {
    /// LiquidContainer's `maxStackSize` field (the non-crude stack limit).
    pub max_stack_size: i32,
    /// The parent VehicleModuleStorage's `Vehicle.inEditableLocation` (on a lift), from the host.
    pub in_editable_location: bool,
}

pub fn is_crude(io: &Io, id: u64) -> bool {
    l(io, id).crude.is_some()
}

/// port: LiquidContainerCrude.CanAcceptItem — `amount` is the offered item's.
pub fn can_accept_item(io: &mut Io, id: u64, short: &str, amount: i32) -> bool {
    let x = lm(io, id);
    let Some(c) = x.crude.clone() else { return false };
    if !x.valid_items.iter().any(|s| s == short) {
        return false;
    }
    if short != CRUDE {
        x.max_stack = c.max_stack_size;
        return true;
    }
    x.max_stack = MAX_STACK_SIZE_CRUDE;
    !c.in_editable_location && amount <= MAX_STACK_SIZE_CRUDE
}

/// port: LiquidContainerCrude.OnItemAddedOrRemoved — after LiquidContainer's.
pub fn on_item_added_or_removed(io: &mut Io, id: u64, added: bool) {
    traced(io, "LiquidContainerCrude.OnItemAddedOrRemoved", Some(id), || vec![("added", flag(added))], |io| {
        crate::liquid::on_item_added_or_removed(io, id, added);
        let crude = added && l(io, id).item.as_ref().is_some_and(|i| i.short == CRUDE);
        let x = lm(io, id);
        let Some(c) = x.crude.as_ref() else { return };
        x.max_stack = if crude { MAX_STACK_SIZE_CRUDE } else { c.max_stack_size };
        io.host_invokes.push((id, if crude { LOCK_ITEM } else { SYNC_STACK }));
    })
}
