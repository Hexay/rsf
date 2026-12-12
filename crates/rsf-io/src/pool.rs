//! PaddlingPool (paddling and above-ground pools): a LiquidContainer whose fill level sets FilledUp
//! (Reserved4) and rides the network update; it draws no power. Not ported: the splash grid
//! (`WantsSplash`/`DoSplash`), `OnInventoryDirty`'s network update.

use crate::graph::{Io, RESERVED4, Send};
use crate::liquid::{self, l};
use crate::trace::{flag, traced};

/// port: PaddlingPool.GetNormalisedFillLevel — slot 0's amount over `maxStackSize`.
pub fn fill_level(io: &Io, id: u64) -> f32 {
    crate::trace::mark("PaddlingPool.GetNormalisedFillLevel");
    let x = l(io, id);
    x.item.as_ref().map_or(0.0, |i| i.amount as f32 / x.max_stack as f32)
}

/// port: PaddlingPool.OnItemAddedOrRemoved — LiquidContainer's, then FilledUp and an update.
pub fn on_item_added_or_removed(io: &mut Io, id: u64, added: bool) {
    traced(io, "PaddlingPool.OnItemAddedOrRemoved", Some(id), || vec![("added", flag(added))], |io| {
        liquid::on_item_added_or_removed(io, id, added);
        let full = fill_level(io, id) >= 1.0;
        io.flags_scope(id, Some(Send::Update), |io| io.m(id).set(RESERVED4, full));
        io.send(id, Send::Update);
    })
}
