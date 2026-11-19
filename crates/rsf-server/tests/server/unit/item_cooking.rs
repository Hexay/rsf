use rsf_server::item::cooking::*;
use rsf_server::truth::base_items::Cookable;

fn raw() -> Cookable {
    Cookable {
        become_on_cooked: Some("chicken.cooked".into()),
        cook_time: 30.0,
        amount_of_become: 1.0,
        low_temp: 150,
        high_temp: 250,
        set_cooking_flag: true,
    }
}

#[test]
fn cooks_only_in_range_and_marks_five_second_steps() {
    let mut item = crate::item::Item::new(1, &crate::truth::ItemDefinition::default(), 3, 0);
    item.cook_time = 30.0;
    assert_eq!(step(&raw(), &item, 21.0, 1.0), Step::Idle { unflag: false });
    assert_eq!(step(&raw(), &item, 200.0, 1.0), Step::Cooking { flag: true, left: 29.0, dirty: true });
    item.cook_time = 2.0;
    assert_eq!(step(&raw(), &item, 200.0, 65.0), Step::Cooked { flag: true, count: 3, left: 27.0 });
    assert_eq!(become_amount(&Cookable { amount_of_become: 1.5, ..raw() }, 1, || 0.2), 2);
}
