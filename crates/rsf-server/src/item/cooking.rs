//! `ItemModCookable.CycleCooking`'s arithmetic, shared by ovens (`base::cook`) and a player's
//! containers (`entity::inventory_cook`); each owner places the product its own way.

use super::Item;
use crate::truth::base_items::Cookable;

/// `Item.Flag.Cooking`.
pub const COOKING: i32 = 0x10;

/// What one `CycleCooking(item, delta)` does to `item`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Step {
    /// Out of the cooking range (or done): the Cooking flag drops if it was set.
    Idle { unflag: bool },
    /// Still cooking: `cookTimeLeft` is `left`; `dirty` when it crossed a 5 s mark.
    Cooking { flag: bool, left: f32, dirty: bool },
    /// `count` of the stack cooked (removed or shrunk); `cookTimeLeft` restarts at `left`.
    Cooked { flag: bool, count: i32, left: f32 },
}

/// port: ItemModCookable.CycleCooking up to the product — `temperature` is `item.temperature`.
#[crate::probe::hit]
pub fn step(c: &Cookable, item: &Item, temperature: f32, delta: f32) -> Step {
    if !c.can_be_cooked_at(temperature) || item.cook_time < 0.0 {
        return Step::Idle { unflag: c.set_cooking_flag && item.has_flag(COOKING) };
    }
    let flag = c.set_cooking_flag && !item.has_flag(COOKING);
    let left = item.cook_time - delta;
    if left > 0.0 {
        let dirty = (item.cook_time / 5.0).floor() != (left / 5.0).floor();
        return Step::Cooking { flag, left, dirty };
    }
    let over = -left;
    let count = (1 + (over / c.cook_time).floor() as i32).min(item.amount);
    Step::Cooked { flag, count, left: c.cook_time - over % c.cook_time }
}

/// `amountOfBecome × count`, a fractional remainder won when `roll()` (`Random.value`) is under
/// it.
pub fn become_amount(c: &Cookable, count: i32, roll: impl FnOnce() -> f32) -> i32 {
    let total = c.amount_of_become * count as f32;
    let n = total.floor() as i32;
    if total != n as f32 && roll() < total - n as f32 { n + 1 } else { n }
}

/// `step` applied to the item in place; `Some(count)` when that many cooked (the caller removes
/// an emptied stack and adds the product).
pub fn apply(item: &mut Item, s: Step) -> (bool, Option<i32>) {
    match s {
        Step::Idle { unflag } => {
            if unflag {
                item.flags &= !COOKING;
            }
            (unflag, None)
        }
        Step::Cooking { flag, left, dirty } => {
            if flag {
                item.flags |= COOKING;
            }
            item.cook_time = left;
            (flag || dirty, None)
        }
        Step::Cooked { flag, count, left } => {
            if flag {
                item.flags |= COOKING;
            }
            item.cook_time = left;
            item.amount -= count;
            (true, Some(count))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw() -> Cookable {
        Cookable {
            become_on_cooked: Some("chicken.cooked".into()),
            cook_time: 30.0,
            amount_of_become: 1.0,
            low_temp: 150,
            high_temp: 250,
            set_cooking_flag: true,
        }
    }

    #[test]
    fn cooks_only_in_range_and_marks_five_second_steps() {
        let mut item = crate::item::Item::new(1, &crate::truth::ItemDefinition::default(), 3, 0);
        item.cook_time = 30.0;
        assert_eq!(step(&raw(), &item, 21.0, 1.0), Step::Idle { unflag: false });
        assert_eq!(step(&raw(), &item, 200.0, 1.0), Step::Cooking { flag: true, left: 29.0, dirty: true });
        item.cook_time = 2.0;
        assert_eq!(step(&raw(), &item, 200.0, 65.0), Step::Cooked { flag: true, count: 3, left: 27.0 });
        assert_eq!(become_amount(&Cookable { amount_of_become: 1.5, ..raw() }, 1, || 0.2), 2);
    }
}
