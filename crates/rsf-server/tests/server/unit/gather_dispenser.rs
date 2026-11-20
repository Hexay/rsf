use rsf_server::gather::dispenser::*;
use rsf_server::truth::components::GatherType;

#[test]
fn pinned_gives_choose_the_item() {
    let item = |itemid| ItemAmount { itemid, amount: 10.0, start: 10.0 };
    let d = Dispenser {
        gather_type: GatherType::Flesh,
        contained: vec![item(1), item(2), item(3)],
        finish_bonus: Vec::new(),
        max_destroy_fraction_for_finish_bonus: 0.2,
        force_full_finish_bonus: false,
        fraction_remaining: 1.0,
        categories_remaining: 3,
        starting_item_counts: 30.0,
    };
    let mut rng = crate::sim::SimRng::default();
    for want in 0..3 {
        assert_eq!(d.pick(&mut rng, Some(&[(want as i32 + 1, 13)])), Some(want));
    }
    assert!(d.pick(&mut rng, Some(&[(9, 1)])).is_some());
}
