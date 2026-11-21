use rsf_physics::v3;
use rsf_server::deep_sea_misc_port::{PortalBoundsInputs, get_entrance_portal_bounds};
use rsf_server::deployable::sculpture_port::{Sculpture, grid_bounds, reset_block_exclude_layers};
use rsf_server::entity::trigger_overrides_port::trigger_notify_pre_process;
use rsf_server::spawn_group::dungeon_port::{Dungeon, get_grid_state, set_entrance};
use rsf_server::world::world_misc_port::{get_element_rect, is_prefab_allowed};

#[test]
fn dungeon_entrance_sets_its_spine() {
    let mut d = Dungeon { grid: vec![false; 36], grid_resolution: 6, seed: 7, ..Default::default() };
    set_entrance(&mut d, 3, 0);
    for y in 0..5 {
        assert!(get_grid_state(&d, 3, y));
    }
    assert!(!get_grid_state(&d, 2, 0) && !get_grid_state(&d, 4, 2));
    assert!(!get_grid_state(&d, -1, 0) && !get_grid_state(&d, 6, 0));
    assert_ne!(d.seed, 7);
}

#[test]
fn prefab_lists_and_element_rect() {
    let (b, w) = (vec!["bad".to_string()], vec!["good".to_string()]);
    assert!(!is_prefab_allowed("a/good_bad", &b, &w));
    assert!(is_prefab_allowed("a/good", &b, &w));
    assert!(!is_prefab_allowed("a/other", &b, &w));
    assert!(is_prefab_allowed("a/other", &b, &[]));
    assert_eq!(get_element_rect(v3(-100.0, 0.0, -50.0), v3(200.0, 0.0, 100.0), 1, (1, 0)), (0.0, -50.0, 100.0, 50.0));
}

#[test]
fn sculpture_bounds_and_reset() {
    let mut s = Sculpture { grid_offset: v3(16.0, 0.0, 16.0), grid_scale: 0.5, exclude_layers: 0x1000, push_velocity: 5.0, ..Default::default() };
    assert_eq!(grid_bounds(&s), (v3(-8.0, 0.0, -8.0), v3(16.0, 16.0, 16.0)));
    reset_block_exclude_layers(&mut s);
    assert_eq!((s.exclude_layers, s.push_velocity), (0, 0.25));
}

#[test]
fn entrance_bounds_and_notify_preprocess() {
    let i = PortalBoundsInputs {
        world_extents: v3(6000.0, 0.0, 6000.0),
        margin_size: v3(12000.0, 0.0, 12000.0),
        terrain_size_x: 4000.0,
        boundary_start: 100.0,
        boundary_offset: 25.0,
        island_distance: 750.0,
    };
    assert_eq!(get_entrance_portal_bounds(&i, 3, 300.0, 300.0, 0.0), Some((v3(0.0, 0.0, -2750.0), v3(12000.0, 300.0, 300.0))));
    assert_eq!(get_entrance_portal_bounds(&i, 0, 300.0, 300.0, 0.0), None);
    assert!(trigger_notify_pre_process(true, false, false, true));
    assert!(!trigger_notify_pre_process(true, false, true, true));
}
