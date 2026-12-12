//! Visual food (`visualFood` ovens: campfire, BBQ, stove): the `cookingItems` the network snapshot
//! carries, their progress (`CookVisuals`) and bookkeeping as items come and go.

use serde_json::Value;

use super::{CookingItem, Oven, OvenEnv, OvenItem, traced};

/// port: BaseOven.OnItemAddedOrRemovedVisualFood — an input added gets a cooking item; a removed
/// one (uid still valid) loses its own, and finished ones of its kind go when no output holds it.
pub fn on_item_added_or_removed_visual_food(env: &mut dyn OvenEnv, o: &mut Oven, item: &OvenItem, added: bool) {
    let me = o.clone();
    let args = [
        ("bAdded", Value::from(added)),
        ("item.info.itemid", Value::from(item.itemid)),
        ("item.amount", Value::from(item.amount)),
        ("item.position", Value::from(item.position)),
    ];
    traced(env, "BaseOven.OnItemAddedOrRemovedVisualFood", &me, &args, |env| {
        let lo = o.def.input_index();
        if added {
            if let Some(i) = (lo..lo + o.def.input_slots).find(|&i| o.slot(i).is_some_and(|s| o.items[s].uid == item.uid)) {
                add_visual_food(env, o, item, i - lo);
            }
            return;
        }
        if item.uid != 0 {
            try_remove_visual_food(env, o, item.uid);
        }
        remove_finished_visual_food(env, o, item.itemid);
    })
}

/// port: BaseOven.AddVisualFood — a finished one in the slot makes way; the item's cooking entry.
fn add_visual_food(env: &mut dyn OvenEnv, o: &mut Oven, item: &OvenItem, slot: i32) {
    if !o.def.visual_food {
        return;
    }
    if let Some(c) = o.cooking_items.iter().find(|c| c.slot_index == slot).copied() {
        if c.progress != 1.0 {
            return;
        }
        try_remove_visual_food(env, o, c.item);
    }
    let byproduct = env.item_info(item.itemid).and_then(|d| d.cookable).and_then(|c| c.become_on_cooked).unwrap_or(0);
    o.cooking_items.push(CookingItem {
        item: item.uid,
        slot_index: slot,
        progress: 0.0,
        itemid: item.itemid,
        byproduct_itemid: byproduct,
        initial_stack: item.amount,
    });
    env.send_update(o);
}

/// port: BaseOven.TryRemoveVisualFood(ItemId)
fn try_remove_visual_food(env: &mut dyn OvenEnv, o: &mut Oven, uid: u64) {
    o.cooking_items.retain(|c| c.item != uid);
    env.send_update(o);
}

/// port: BaseOven.RemoveFinishedVisualFood
fn remove_finished_visual_food(env: &mut dyn OvenEnv, o: &mut Oven, cooked: i32) {
    let (lo, hi) = (o.def.output_index(), o.def.output_index() + o.def.output_slots);
    let held = (lo..hi).any(|i| o.slot(i).is_some_and(|s| o.items[s].itemid == cooked));
    if !held {
        o.cooking_items.retain(|c| !(c.progress == 1.0 && c.byproduct_itemid == cooked));
    }
    env.send_update(o);
}

/// port: BaseOven.UpdateVisualFoodAmount (OnItemAddedToStack / OnItemRemovedFromStack)
pub fn update_visual_food_amount(o: &mut Oven, uid: u64, amount: i32) {
    for c in o.cooking_items.iter_mut().filter(|c| c.item == uid) {
        c.progress = 0.0;
        c.initial_stack = amount;
    }
}

/// port: BaseOven.CookVisuals — each unfinished entry's progress from its slot's stack and
/// `cookTimeLeft`; an emptied slot finishes it.
pub fn cook_visuals(env: &mut dyn OvenEnv, o: &mut Oven) {
    let me = o.clone();
    traced(env, "BaseOven.CookVisuals", &me, &[], |env| {
        let lo = o.def.input_index();
        for k in 0..o.cooking_items.len() {
            let c = o.cooking_items[k];
            if c.progress == 1.0 {
                continue;
            }
            let Some(s) = o.slot(c.slot_index + lo) else {
                o.cooking_items[k].progress = 1.0;
                continue;
            };
            let it = &o.items[s];
            let cook_time = env.item_info(it.itemid).and_then(|d| d.cookable).map_or(0.0, |c| c.cook_time);
            // Mono evaluates the expression in double and rounds once
            let done = (c.initial_stack - it.amount) as f64 + (1.0 - it.cook_time_left as f64 / cook_time as f64);
            o.cooking_items[k].progress = (done / c.initial_stack as f64) as f32;
        }
    })
}
