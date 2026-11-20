use rsf_server::item::contents::*;

#[test]
fn armor_slot_rolls_follow_the_chance_table() {
    assert_eq!(armor_slot_count(0.6, 0.0, 0, 3), 0);
    assert_eq!(armor_slot_count(0.4, 0.0, 0, 3), 0);
    assert_eq!(armor_slot_count(0.2, 0.0, 0, 3), 1);
    assert_eq!(armor_slot_count(0.07, 0.0, 0, 3), 2);
    assert_eq!(armor_slot_count(0.01, 0.0, 1, 3), 3);
}
