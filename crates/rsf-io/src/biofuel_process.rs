//! BiofuelGenerator's cook tick (`ProcessFood`), the fuel output and stirring; the inventory
//! changes the host reports (players' moves) and `ItemManager.DoRemoves` for used-up food.

use crate::biofuel::{BioItem, OUTPUT_SLOT, UPDATE_STIR_CHARGE, b, bm, can_process_food, get_fuel_yield, get_process_duration, is_organic_matter, is_powered, is_stirred, output_space, update_processing_progress};
use crate::biofuel_items::{on_food_added, on_item_added, on_item_removed, set_stirred};
use crate::graph::Io;
use crate::kind::Kind;
use crate::trace::{float, traced};
use rsf_unity::mathf::floor_to_int;

/// `BiofuelGenerator.StirTime`
pub const STIR_TIME: f32 = 10.0;

/// port: BiofuelGenerator.ProcessFood() — the invoke: `elapsed` since the last run.
pub fn process_food_invoke(io: &mut Io, id: u64) {
    traced(io, "BiofuelGenerator.ProcessFood", Some(id), Vec::new, |io| {
        let t = io.clock.time;
        let x = bm(io, id);
        let elapsed = t - x.last_process_time;
        x.last_process_time = t;
        process_food(io, id, elapsed);
    })
}

/// port: BiofuelGenerator.ProcessFood(float) — each food slot cooks down `elapsed`; a finished
/// unit adds its yield, restarts its cook time, is used and the fuel goes out.
pub fn process_food(io: &mut Io, id: u64, elapsed: f32) {
    traced(io, "BiofuelGenerator.ProcessFood", Some(id), || vec![("elapsed", float(elapsed))], |io| {
        output_processed_fuel(io, id);
        for i in 0..OUTPUT_SLOT {
            let x = b(io, id);
            let Some(k) = x.slot(i).filter(|&k| is_organic_matter(x, &x.items[k])) else { continue };
            let mut left = elapsed;
            // `slot.parent == inventory`: a used-up item leaves at DoRemoves (amount 0 first)
            while left > 0.0 && b(io, id).items[k].amount > 0 && can_process_food(io, id) {
                let x = bm(io, id);
                x.dirty = true;
                let it = &mut x.items[k];
                let before = it.cook_time_left;
                let step = left.min(before.max(0.0));
                it.cook_time_left -= step;
                left -= step;
                let after = it.cook_time_left;
                if after > 0.0001 {
                    if floor_to_int(before / 5.0) != floor_to_int(after / 5.0) {
                        x.marked = true;
                    }
                    break;
                }
                let it = x.items[k].clone();
                let fuel = x.processed_fuel + get_fuel_yield(x, &it);
                x.set_processed_fuel(fuel);
                x.items[k].cook_time_left = get_process_duration(x, &it);
                use_item(x, k);
                output_processed_fuel(io, id);
            }
        }
        update_processing_progress(io, id);
    })
}

/// `Item.UseItem(1)`: down by one; the last one is removed (position -1, amount 0).
fn use_item(x: &mut crate::biofuel::Biofuel, k: usize) {
    let it = &mut x.items[k];
    it.amount -= 1;
    if it.amount <= 0 {
        (it.amount, it.position, it.removing) = (0, -1, true);
    }
    (x.dirty, x.marked) = (true, true);
}

/// port: BiofuelGenerator.OutputProcessedFuel — whole processed units, up to the stir charge and
/// the output space, become low grade fuel in slot 3; an exhausted charge unstirs.
pub fn output_processed_fuel(io: &mut Io, id: u64) {
    traced(io, "BiofuelGenerator.OutputProcessedFuel", Some(id), Vec::new, |io| {
        if !is_powered(io, id) || !is_stirred(io, id) {
            return;
        }
        let x = b(io, id);
        let n = floor_to_int(x.processed_fuel + 0.0001).min(floor_to_int(x.stir_charge)).min(output_space(x));
        if n <= 0 {
            return;
        }
        move_fuel_to_output(io, id, n);
        let x = bm(io, id);
        x.set_processed_fuel((x.processed_fuel - n as f32).max(0.0));
        x.set_stir_charge((x.stir_charge - n as f32).max(0.0));
        if x.stir_charge <= 0.0 {
            set_stirred(io, id, false);
        }
    })
}

/// `ItemManager.Create(LowGradeFuel, n)` + `MoveToContainer(inventory, 3)`: onto the fuel there
/// (`onItemAddedToStack`), else a new item in the empty slot (`OnItemAddedOrRemoved`).
fn move_fuel_to_output(io: &mut Io, id: u64, n: i32) {
    let x = bm(io, id);
    (x.dirty, x.marked) = (true, true);
    if let Some(k) = x.slot(OUTPUT_SLOT) {
        x.merged += 1;
        x.items[k].amount += n;
        on_food_added(io, id, k, n);
        return;
    }
    let item = BioItem { itemid: x.fuel_item, amount: n, position: OUTPUT_SLOT, stackable: x.fuel_stack, ..Default::default() };
    x.items.push(item);
    let k = x.items.len() - 1;
    on_item_added(io, id, k);
}

/// port: BiofuelGenerator.IsStirring
pub fn is_stirring(io: &Io, id: u64) -> bool {
    !is_stirred(io, id) && b(io, id).stir_mount.is_some() && b(io, id).mounted.is_some()
}

/// port: BiofuelGenerator.UpdateStirCharge — the charge follows the 10 s stir while mounted.
pub fn update_stir_charge(io: &mut Io, id: u64) {
    traced(io, "BiofuelGenerator.UpdateStirCharge", Some(id), Vec::new, |io| {
        if !is_stirring(io, id) {
            return set_stirred(io, id, false);
        }
        let rt = io.clock.realtime;
        let x = bm(io, id);
        let charge = ((rt - x.stir_start_time) / STIR_TIME).clamp(0.0, 1.0) * x.fuel_per_stir.max(1) as f32;
        x.set_stir_charge(charge);
    })
}

/// port: BiofuelGenerator.Stir (Start, after the host's `CanInteract`/`CanStir` and a mount that
/// took `player`) — the stir clock and the charge updates.
pub fn stir_started(io: &mut Io, id: u64, player: u64) {
    let rt = io.clock.realtime;
    let x = bm(io, id);
    x.stir_start_time = rt;
    x.mounted = Some(player);
    io.invoke_repeating(id, UPDATE_STIR_CHARGE, 0.0, 0.1);
}

/// port: BiofuelGenerator.Stir (Complete / Cancel) — `true`: the host dismounts `player`.
pub fn stir_finished(io: &mut Io, id: u64, player: u64, complete: bool, forgiveness: f32) -> bool {
    let x = b(io, id);
    if x.stir_mount.is_none() || x.mounted != Some(player) {
        return false;
    }
    if complete && (x.stir_start_time + STIR_TIME - io.clock.realtime).abs() > forgiveness {
        return false;
    }
    set_stirred(io, id, complete);
    bm(io, id).mounted = None;
    true
}

/// The host's container changed under a player: `now` is its list. New items run
/// `OnItemAddedOrRemoved`, grown stacks `OnFoodAdded`, gone ones the removal (their Cooking flag
/// cleared: returned with uid for the host to apply).
pub fn sync_items(io: &mut Io, id: u64, now: Vec<BioItem>) -> Vec<BioItem> {
    let old: Vec<BioItem> = b(io, id).items.iter().filter(|i| !i.removing).cloned().collect();
    let mut gone = Vec::new();
    for o in &old {
        if !now.iter().any(|n| n.uid == o.uid) {
            let x = bm(io, id);
            let Some(k) = x.item(o.uid) else { continue };
            let mut it = x.items.remove(k);
            on_item_removed(io, id, &mut it);
            gone.push(it);
        }
    }
    for n in now {
        let x = bm(io, id);
        match x.item(n.uid) {
            Some(k) => {
                let grew = n.amount - x.items[k].amount;
                (x.items[k].amount, x.items[k].position) = (n.amount, n.position);
                if grew > 0 {
                    on_food_added(io, id, k, grew);
                }
            }
            None => {
                x.items.push(n);
                let k = x.items.len() - 1;
                on_item_added(io, id, k);
            }
        }
    }
    gone
}

/// `ItemManager.DoRemoves` for the generators' used-up items (call once per frame).
pub fn do_removes(io: &mut Io) {
    let ids: Vec<u64> = io.nodes.of(|k| matches!(k, Kind::Biofuel(_))).filter(|n| matches!(&n.kind, Kind::Biofuel(x) if x.items.iter().any(|i| i.removing))).map(|n| n.id).collect();
    for id in ids {
        while let Some(k) = b(io, id).items.iter().position(|i| i.removing) {
            let mut it = bm(io, id).items.remove(k);
            bm(io, id).dirty = true;
            on_item_removed(io, id, &mut it);
        }
    }
}
