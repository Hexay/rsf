use rsf_server::deep_sea_scatter::*;

#[test]
fn same_kind_keeps_min_dist_earlier_kinds_only_radii() {
    let mut s = Scatter::new(&[CITY, ISLAND, GHOST_SHIP, RHIB]);
    let mut r = s.start(ISLAND);
    assert_eq!(s.next(&mut r, |_, _| (-5900.0, 0.0)), Some((-5900.0, 0.0)));
    // 500 m off: inside the islands' 600 m minDist
    let mut at = [(-5400.0, 0.0), (-5200.0, 0.0)].into_iter();
    assert_eq!(s.next(&mut r, |_, _| at.next().unwrap()), Some((-5200.0, 0.0)));
    // a ghost ship 350 m off an island: only the island's 300 m radius applies
    let mut g = s.start(GHOST_SHIP);
    assert_eq!(s.next(&mut g, |_, _| (-5900.0, 350.0)), Some((-5900.0, 350.0)));
}
