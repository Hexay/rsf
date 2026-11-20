#[test]
fn despawn_rarity_wins_over_rarity_and_none_is_one() {
    assert_eq!(rsf_server::truth::rarity::despawn_multiplier("None", "None"), 1);
    assert_eq!(rsf_server::truth::rarity::despawn_multiplier("None", "VeryRare"), 12);
    assert_eq!(rsf_server::truth::rarity::despawn_multiplier("Common", "VeryRare"), 1);
    assert_eq!(rsf_server::truth::rarity::despawn_multiplier("Rare", "None"), 8);
}
