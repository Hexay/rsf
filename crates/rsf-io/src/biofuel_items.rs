//! BiofuelGenerator's lifecycle (ServerInit, PostServerLoad), item callbacks and SetStirred.

use crate::biofuel::{BioItem, COOKING, DISMOUNT_ALL, OUTPUT_SLOT, PROCESS_FOOD, UPDATE_STIR_CHARGE, b, bm, get_process_duration, is_organic_matter, is_stirred, update_processing_progress};
use crate::graph::{Io, RESERVED1, Send};
use crate::trace::{flag, int, traced};

/// port: BiofuelGenerator.SetStirred — the charge full or empty, `Reserved1`, the progress.
pub fn set_stirred(io: &mut Io, id: u64, stirred: bool) {
    traced(io, "BiofuelGenerator.SetStirred", Some(id), || vec![("stirred", flag(stirred))], |io| {
        io.cancel_invoke(id, UPDATE_STIR_CHARGE);
        let x = bm(io, id);
        let charge = if stirred { x.fuel_per_stir.max(1) as f32 } else { 0.0 };
        x.set_stir_charge(charge);
        io.flags_scope(id, Some(Send::Update), |io| io.m(id).set(RESERVED1, stirred));
        update_processing_progress(io, id);
    })
}

/// port: BiofuelGenerator.ServerInit — `lastProcessTime`, the ProcessFood invoke (the stir mount
/// is the host's: spawned unless a save loads).
pub fn server_init(io: &mut Io, id: u64) {
    let t = io.clock.time;
    bm(io, id).last_process_time = t;
    io.invoke_randomized(id, PROCESS_FOOD, 1.0, 1.0, 0.5);
}

/// port: BiofuelGenerator.PostServerLoad — a save without a stir charge is unstirred.
pub fn post_server_load(io: &mut Io, id: u64) {
    traced(io, "BiofuelGenerator.PostServerLoad", Some(id), Vec::new, |io| {
        if !is_stirred(io, id) || b(io, id).stir_charge <= 0.0 {
            set_stirred(io, id, false);
        }
        update_processing_progress(io, id);
    })
}

/// port: BiofuelGenerator.OnFoodAdded — food arriving (not while loading) undoes the stir.
pub fn on_food_added(io: &mut Io, id: u64, k: usize, amount: i32) {
    let args = || vec![("amount", int(amount))];
    traced(io, "BiofuelGenerator.OnFoodAdded", Some(id), args, |io| {
        let x = b(io, id);
        let it = &x.items[k];
        if x.loading || amount <= 0 || it.position < 0 || it.position >= OUTPUT_SLOT || !is_organic_matter(x, it) {
            return;
        }
        set_stirred(io, id, false);
        if b(io, id).mounted.is_some() {
            bm(io, id).mounted = None;
            io.host_invokes.push((id, DISMOUNT_ALL));
        }
    })
}

/// port: BiofuelGenerator.OnItemAddedOrRemoved (added) — food gets its cook time and undoes the
/// stir.
pub fn on_item_added(io: &mut Io, id: u64, k: usize) {
    traced(io, "BiofuelGenerator.OnItemAddedOrRemoved", Some(id), || vec![("added", flag(true))], |io| {
        let x = bm(io, id);
        let it = x.items[k].clone();
        if it.position < OUTPUT_SLOT && is_organic_matter(x, &it) {
            if !x.loading {
                x.items[k].cook_time_left = get_process_duration(x, &it);
            }
            on_food_added(io, id, k, it.amount);
            let x = bm(io, id);
            (x.dirty, x.marked) = (true, true);
        }
        update_processing_progress(io, id);
    })
}

/// port: BiofuelGenerator.OnItemAddedOrRemoved (removed) — `item` has left the list; it loses
/// its Cooking flag.
pub fn on_item_removed(io: &mut Io, id: u64, item: &mut BioItem) {
    traced(io, "BiofuelGenerator.OnItemAddedOrRemoved", Some(id), || vec![("added", flag(false))], |io| {
        if item.flags & COOKING != 0 {
            item.flags &= !COOKING;
            bm(io, id).marked = true;
        }
        update_processing_progress(io, id);
    })
}
