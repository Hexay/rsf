use rsf_server::vehicle::engine::train_damage::recent_damage;

#[test]
fn recent_damage_keeps_a_stale_first_entry() {
    let mut r = vec![(0.0, 50.0), (20.0, 60.0), (21.0, 70.0)];
    assert_eq!(recent_damage(&mut r, 25.0, 10.0), 130.0);
    assert_eq!(r.len(), 3);
    let mut r = vec![(0.0, 1.0), (1.0, 50.0), (20.0, 60.0)];
    assert_eq!(recent_damage(&mut r, 25.0, 10.0), 60.0);
    assert_eq!(r, vec![(20.0, 60.0)]);
}
