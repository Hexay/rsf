use rsf_server::world::safe_zone_trigger::Contacts;

#[test]
fn membership_lands_a_step_late() {
    let mut c = Contacts::default();
    assert!(c.settled(&[]));
    assert!(!c.advance(vec![0]));
    assert!(c.inside.is_empty());
    assert!(c.advance(vec![0]));
    assert_eq!(c.inside, [0]);
    assert!(c.settled(&[0]));
    assert!(!c.advance(vec![]));
    assert!(c.advance(vec![]));
    assert!(c.inside.is_empty());
}
