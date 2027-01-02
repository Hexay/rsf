use rsf_server::events::heli::sync_vars_port::auto_save_sync_vars;
use rsf_server::spawn_group::group_port::*;

#[test]
fn tier_mask_and_era() {
    assert_eq!(tier_to_mask(0), 0);
    assert_eq!(tier_to_mask(1 | 4), 0x400_0000 | 0x1000_0000);
    assert!(is_active_in_era(0, 3) && is_active_in_era(2, 2) && !is_active_in_era(1, 2));
}

#[test]
fn weights_and_player_count() {
    assert_eq!(density_prefab_weight(None), 1.0);
    assert_eq!(density_prefab_weight(Some(3)), 3.0);
    assert_eq!(rail_prefab_weight(Some(2.0),Some(true), 3), 6.0);
    assert_eq!(rail_prefab_weight(None, None, 3), 1.0);
    assert_eq!((player_count(0, 7), player_count(40, 7)), (7, 40));
}

#[test]
fn heli_flee_marker_sync_var_is_le_u64() {
    assert_eq!(auto_save_sync_vars(0x0102), vec![2, 1, 0, 0, 0, 0, 0, 0]);
}
