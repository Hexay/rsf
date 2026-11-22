//! `ItemAmount` / `ItemAmountRanged` members over `gather::dispenser::ItemAmount`
//! (`itemid` 0 = no definition; `start` = `startAmount`) (ItemAmount.cs, ItemAmountRanged.cs).
//! Breadth pass: unwired.

use super::dispenser::ItemAmount;
use crate::rand::Draw;

/// port: ItemAmount.get_itemid — 0 without a definition.
#[crate::probe::hit]
pub fn itemid(a: &ItemAmount) -> i32 {
    a.itemid
}

/// port: ItemAmount.GetAmount
#[crate::probe::hit]
pub fn get_amount(a: &ItemAmount) -> f32 {
    a.amount
}

/// port: ItemAmount.OnAfterDeserialize — `startAmount = amount`.
#[crate::probe::hit]
pub fn on_after_deserialize(a: &mut ItemAmount) {
    a.start = a.amount;
}

/// port: ItemAmount.OnBeforeSerialize — nothing.
#[crate::probe::hit]
pub fn on_before_serialize(_a: &mut ItemAmount) {}

/// port: ItemAmountRanged.GetAmount — `Random.Range(amount, maxAmount)` when the max is above it.
#[crate::probe::hit]
pub fn ranged_get_amount(a: &ItemAmount, max_amount: f32, rng: &mut impl Draw) -> f32 {
    if max_amount > 0.0 && max_amount > a.amount {
        return rng.range(a.amount, max_amount);
    }
    a.amount
}

/// port: ItemAmount.SerialiseList — `(amount, itemID)` lists.
#[crate::probe::hit]
pub fn serialise_list(list: &[ItemAmount]) -> (Vec<f32>, Vec<i32>) {
    (list.iter().map(|a| a.amount).collect(), list.iter().map(|a| a.itemid).collect())
}

/// port: ItemAmount.DeserialiseList — nothing when the lists' lengths differ; `known` is
/// `ItemManager.FindItemDefinition` (unknown ids become itemid 0).
#[crate::probe::hit]
pub fn deserialise_list(target: &mut Vec<ItemAmount>, amount: &[f32], item_id: &[i32], known: impl Fn(i32) -> bool) {
    target.clear();
    if amount.len() == item_id.len() {
        for (&amt, &id) in amount.iter().zip(item_id) {
            let itemid = if known(id) { id } else { 0 };
            target.push(ItemAmount { itemid, amount: amt, start: amt });
        }
    }
}
