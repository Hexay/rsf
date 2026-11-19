use rsf_server::deep_sea_portals::entrance_bounds;

#[test]
fn entrance_portals_sit_where_vanillas_do_on_a_1000_world() {
    assert_eq!(entrance_bounds(1000.0), (1215.0, 3000.0));
}
