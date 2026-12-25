//! `Rarity` (`ItemDefinition.rarity` / `despawnRarity`) and what it sets.

/// `Rarity` by name: None 0 … VeryRare 4.
fn rarity(name: &str) -> i32 {
    match name {
        "Common" => 1,
        "Uncommon" => 2,
        "Rare" => 3,
        "VeryRare" => 4,
        _ => 0,
    }
}

/// Scrap to research an item of `rarity_name`.
pub fn research_cost(rarity_name: &str) -> i32 {
    match rarity(rarity_name) {
        1 => 15,
        2 => 30,
        3 => 60,
        _ => 120,
    }
}

/// `Item.despawnMultiplier`'s rule, per definition: `despawnRarity`, else `rarity`; `(r - 1) * 4`
/// in 1..=100 (the redirect's, `isRedirectOf`, is applied in `truth::items`).
pub fn despawn_multiplier(despawn_rarity: &str, rarity_name: &str) -> i32 {
    let mut v = rarity(despawn_rarity);
    if v == 0 {
        v = rarity(rarity_name);
    }
    ((v - 1) * 4).clamp(1, 100)
}
