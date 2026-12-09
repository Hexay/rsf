//! Item-definition checks the IO classes run (crafters, liquid containers, workbench slots): pure
//! over item ids and amounts; an item mod's own test is the host's ([`Env`]).

use crate::env::Env;

/// port: LiquidContainer.CanAcceptItem — any item with no `ValidItems`, else one of them.
pub fn liquid_can_accept_item(valid_items: &[i32], item: i32) -> bool {
    valid_items.is_empty() || valid_items.contains(&item)
}

/// port: ItemMod.CanDoAction — every sibling mod `Passes(item)`.
pub fn item_mod_can_do_action(env: &mut dyn Env, sibling_mods: &[&str], item: u64) -> bool {
    sibling_mods.iter().all(|m| env.item_mod_passes(m, item))
}

/// port: Workbench.get_UpgradeSlotCount
pub fn workbench_upgrade_slot_count(upgrade_slot_count: i32) -> i32 {
    upgrade_slot_count.max(0)
}

/// `ItemAmount`: the definition, `amount`, `startAmount`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ItemAmount {
    pub itemid: i32,
    pub amount: f32,
    pub start_amount: f32,
}

/// port: ItemBlueprint.ApplyMultiplierToIngredients — `amount = RoundToInt(startAmount × multiplier)`.
pub fn apply_multiplier_to_ingredients(ingredients: &mut [ItemAmount], multiplier: f32) {
    for i in ingredients {
        i.amount = rsf_unity::mathf::round_to_int(i.start_amount * multiplier) as f32;
    }
}

/// port: ItemBlueprint.get_targetItem — the ItemDefinition on the blueprint's own object (one
/// per item: the blueprint's item id).
pub fn blueprint_target_item(blueprint_itemid: i32) -> i32 {
    blueprint_itemid
}

/// port: ItemBlueprint.get_NeedsSteamDLC — the target item names a `steamDlc`.
pub fn blueprint_needs_steam_dlc(target_item_steam_dlc: Option<&str>) -> bool {
    target_item_steam_dlc.is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multiplier_rounds_to_even() {
        let mut v = [ItemAmount { itemid: 1, amount: 0.0, start_amount: 5.0 }, ItemAmount { itemid: 2, amount: 0.0, start_amount: 3.0 }];
        apply_multiplier_to_ingredients(&mut v, 0.5);
        assert_eq!((v[0].amount, v[1].amount), (2.0, 2.0));
        assert!(liquid_can_accept_item(&[], 7) && !liquid_can_accept_item(&[1, 2], 7));
    }
}
