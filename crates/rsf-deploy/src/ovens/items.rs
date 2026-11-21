//! The oven's container: `Item.MoveToContainer` into it (a cooked product, a byproduct, a deposit),
//! `OnItemAddedOrRemoved` (+ ElectricOven's), and the engine's purge of removed items.

use serde_json::Value;

use super::slots::{can_stack, get_ideal_slot, item_filter, max_stack};
use super::{Kind, Oven, OvenEnv, OvenItem, Update, automatically_start_cooking, flags, item_flags, set_flags, traced};
use super::{state, visual};

/// port: Item.MoveToContainer(ItemContainer,int,bool,bool,BasePlayer,bool) (oven, target) of an item outside it (`player`: the source player) —
/// `target` -1 picks the highest-position stack with room, then `GetIdealSlot`, then the first free
/// slot `CanMoveTo` (ItemFilter) accepts; an occupied target stacks (an auto-placed remainder moves
/// on) and never swaps a loose item. `Err` gives back what did not move.
pub fn move_to_container(env: &mut dyn OvenEnv, o: &mut Oven, mut item: OvenItem, target: i32, player: Option<u64>) -> Result<(), OvenItem> {
    let auto = target == -1;
    let mut t = target;
    if auto {
        if max_stack(env, &item) > 1 {
            for i in 0..o.items.len() {
                let s = o.items[i].clone();
                if s.itemid == item.itemid && s.position > t && can_stack(env, &s, &item) && s.amount < max_stack(env, &s) {
                    t = s.position;
                }
            }
        }
        if t == -1 {
            t = get_ideal_slot(env, o, player, &item);
        }
        if t == -1 {
            for i in 0..o.capacity {
                if o.slot(i).is_none() && can_move_to(env, o, player, &item, i) {
                    t = i;
                    break;
                }
            }
        }
    }
    if t == -1 || !can_move_to(env, o, player, &item, t) {
        return Err(item);
    }
    if let Some(si) = o.slot(t) {
        let s = o.items[si].clone();
        if !can_stack(env, &s, &item) {
            return Err(item);
        }
        let max = max_stack(env, &s);
        if s.amount >= max {
            return Err(item);
        }
        let n = (max - s.amount).min(item.amount);
        o.items[si].amount += n;
        visual::update_visual_food_amount(o, s.uid, s.amount + n);
        item.amount -= n;
        env.dirty(o);
        if item.amount <= 0 {
            return Ok(());
        }
        return if auto { move_to_container(env, o, item, -1, player) } else { Err(item) };
    }
    if o.items.len() as i32 >= o.capacity {
        return Err(item);
    }
    item.position = t;
    o.items.push(item.clone());
    env.dirty(o);
    on_item_added_or_removed(env, o, &item, true);
    Ok(())
}

/// port: Item.CanMoveTo — `CanAcceptItem` (ItemFilter) and the capacity.
fn can_move_to(env: &mut dyn OvenEnv, o: &Oven, player: Option<u64>, item: &OvenItem, slot: i32) -> bool {
    item_filter(env, o, player, item, slot) && slot < o.capacity
}

fn args(item: &OvenItem, added: bool) -> [(&'static str, Value); 5] {
    [
        ("bAdded", Value::from(added)),
        ("sourcePlayer", Value::Null),
        ("item.info.itemid", Value::from(item.itemid)),
        ("item.amount", Value::from(item.amount)),
        ("item.position", Value::from(item.position)),
    ]
}

/// port: BaseOven.OnItemAddedOrRemoved (+ ElectricOven's: a removal unpauses) — the item's
/// `cookTimeLeft` restarts (compostable time in a composter), OnFire / Cooking cleared; the auto
/// state; visual food; `UpdateIsCooking`. An added `item` is in `o.items` (its copy there is the
/// one changed), a removed one already out.
pub fn on_item_added_or_removed(env: &mut dyn OvenEnv, o: &mut Oven, item: &OvenItem, added: bool) {
    let me = o.clone();
    if o.def.kind == Kind::Electric {
        return traced(env, "ElectricOven.OnItemAddedOrRemoved", &me, &args(item, added), |env| {
            base_on_item_added_or_removed(env, o, item, added);
            if !added && o.has(flags::RESERVED8) {
                set_flags(env, o, &[(flags::RESERVED8, false)], Some(Update::Full));
            }
        });
    }
    base_on_item_added_or_removed(env, o, item, added);
}

/// port: BaseOven.OnItemAddedOrRemoved (the base body ElectricOven's override runs first).
pub fn base_on_item_added_or_removed(env: &mut dyn OvenEnv, o: &mut Oven, item: &OvenItem, added: bool) {
    let me = o.clone();
    traced(env, "BaseOven.OnItemAddedOrRemoved", &me, &args(item, added), |env| {
        let info = env.item_info(item.itemid);
        let c = if o.def.kind == Kind::Composter { info.and_then(|d| d.compostable) } else { info.and_then(|d| d.cookable) };
        let mut copy = item.clone();
        let it = match o.items.iter_mut().find(|x| added && x.uid == item.uid) {
            Some(x) => x,
            None => &mut copy,
        };
        if let Some(c) = c {
            it.cook_time_left = c.cook_time;
        }
        let a = it.set(item_flags::ON_FIRE, false);
        let b = it.set(item_flags::COOKING, false);
        if a || b {
            env.dirty(o);
        }
        if automatically_start_cooking(env, o) {
            state::update_auto_state(env, o);
        }
        if o.def.visual_food {
            visual::on_item_added_or_removed_visual_food(env, o, item, added);
        }
        state::update_is_cooking(env, o);
    })
}

/// The engine's `ItemManager.DoRemoves` for the oven: each removed item leaves `itemList` (its
/// uid already returned: 0), then `OnItemAddedOrRemoved(item, false)`.
pub fn purge(env: &mut dyn OvenEnv, o: &mut Oven) {
    while let Some(i) = o.items.iter().position(|x| x.removed) {
        let mut it = o.items.remove(i);
        it.uid = 0;
        on_item_added_or_removed(env, o, &it, false);
    }
}
