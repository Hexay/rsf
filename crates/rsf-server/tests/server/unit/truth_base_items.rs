use serde_json::json;
use serde_json::{Map, Value};

use rsf_server::truth::base_items::*;

#[test]
fn the_last_cook_time_mod_in_item_mod_order_sets_a_new_items_cook_time() {
    let comps = |fert: f64| -> Vec<Map<String, Value>> {
        [json!({"$type": "ItemModCookable", "cookTime": 2.0}), json!({"$type": "ItemModCompostable", "TotalFertilizerProduced": fert})]
            .into_iter()
            .map(|v| v.as_object().unwrap().clone())
            .collect()
    };
    let cookable = parse(&comps(0.3)).and_then(|b| b.cookable);
    let order = |o: &[&str]| o.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    let raw_meat = order(&["ItemModCookable", "ItemModCompostable"]);
    let honeycomb = order(&["ItemModCompostable", "ItemModCookable"]);
    assert_eq!(created_cook_time(&comps(0.3), &raw_meat, cookable.as_ref()), 300.0);
    assert_eq!(created_cook_time(&comps(0.3), &honeycomb, cookable.as_ref()), 2.0);
    assert_eq!(created_cook_time(&comps(0.0), &raw_meat, cookable.as_ref()), 2.0);
    assert_eq!(created_cook_time(&comps(0.3)[1..], &order(&["ItemModCompostable"]), None), 300.0);
    assert_eq!(created_cook_time(&comps(0.3), &[], cookable.as_ref()), 300.0, "no itemModOrder: the components' order");
}
