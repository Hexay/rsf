//! Item definitions as `rsf_deploy::ovens` reads them.

use rsf_deploy::ovens::{self, ItemInfo};

use crate::truth::ItemDefinitions;

/// An item definition as the ovens read it (compostable: fertilizer, 300 s, 29–31°).
pub fn info(defs: &ItemDefinitions, itemid: i32) -> Option<ItemInfo> {
    let d = defs.get(itemid)?;
    let id = |n: Option<&str>| n.and_then(|n| defs.by_name(n)).map(|d| d.itemid);
    let base = d.base.as_ref();
    let cookable = base.and_then(|b| b.cookable.as_ref()).map(|c| ovens::CookInfo {
        become_on_cooked: id(c.become_on_cooked.as_deref()),
        cook_time: c.cook_time,
        amount_of_become: c.amount_of_become,
        low_temp: c.low_temp,
        high_temp: c.high_temp,
        set_cooking_flag: c.set_cooking_flag,
    });
    let compost = base.and_then(|b| b.compost);
    let compostable = compost.map(|amount| ovens::CookInfo {
        become_on_cooked: id(Some("fertilizer")),
        cook_time: 300.0,
        amount_of_become: amount,
        low_temp: 29,
        high_temp: 31,
        set_cooking_flag: false,
    });
    let burnable = base.and_then(|b| b.burnable.as_ref()).map(|b| ovens::BurnInfo {
        fuel_amount: b.fuel_amount,
        byproduct_item: id(b.byproduct_item.as_deref()),
        byproduct_amount: b.byproduct_amount,
        byproduct_chance: b.byproduct_chance,
    });
    Some(ItemInfo {
        stackable: d.stackable,
        cookable,
        compostable,
        burnable,
        cycles: cookable.is_some() || compost.is_some_and(|x| x > 0.0),
    })
}
