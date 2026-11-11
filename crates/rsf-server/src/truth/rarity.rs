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

/// port: Item.despawnMultiplier (getter) — `despawnRarity`, else `rarity`; `(r - 1) * 4` in 1..=100.
#[crate::probe::hit]
pub fn despawn_multiplier(despawn_rarity: &str, rarity_name: &str) -> i32 {
    let mut v = rarity(despawn_rarity);
    if v == 0 {
        v = rarity(rarity_name);
    }
    ((v - 1) * 4).clamp(1, 100)
}

#[cfg(test)]
mod tests {
    #[test]
    fn despawn_rarity_wins_over_rarity_and_none_is_one() {
        assert_eq!(super::despawn_multiplier("None", "None"), 1);
        assert_eq!(super::despawn_multiplier("None", "VeryRare"), 12);
        assert_eq!(super::despawn_multiplier("Common", "VeryRare"), 1);
        assert_eq!(super::despawn_multiplier("Rare", "None"), 8);
    }
}
