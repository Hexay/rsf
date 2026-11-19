use rsf_server::clocks::refrigeration::*;
use rsf_server::item::Item;
use crate::truth::ItemDefinition;

#[test]
fn a_powered_fridge_stops_spoiling_and_counts_chilled_time() {
    let mut item = Item::new(1, &ItemDefinition { spoil_hours: Some(1.0), ..Default::default() }, 1, 0);
    let fridge = Cold { modifier: Some(0.0), arctic: false };
    assert!(deduct(&mut item, fridge, 10.0, false).dirty);
    assert_eq!(item.flags & (REFRIGERATED | IN_REFRIGERATED_CONTAINER), REFRIGERATED | IN_REFRIGERATED_CONTAINER);
    let d = item.instance_data.as_ref().unwrap();
    assert_eq!((d.data_float, d.refrigerated_seconds), (3600.0, 10.0));
    assert!(deduct(&mut item, Cold { modifier: Some(1.0), arctic: false }, 2.0, false).dirty);
    assert_eq!(item.flags & (REFRIGERATED | IN_REFRIGERATED_CONTAINER), 0);
    assert!(!deduct(&mut item, Cold { modifier: Some(0.1), arctic: false }.nested(), 0.5, false).dirty);
    assert_eq!(item.instance_data.as_ref().unwrap().data_float, 3597.5);
}

#[test]
fn food_spoils_once_when_it_crosses_zero() {
    let mut item = Item::new(1, &ItemDefinition { spoil_hours: Some(1.0), ..Default::default() }, 1, 0);
    assert!(!deduct(&mut item, Cold::default(), 3599.0, false).spoiled);
    assert!(deduct(&mut item, Cold::default(), 1.0, false).spoiled);
    assert!(!deduct(&mut item, Cold::default(), 1.0, false).spoiled);
}

#[test]
fn set_dirty_marks_only_an_item_without_instance_data() {
    let mut item = Item::new(1, &ItemDefinition { spoil_hours: Some(1.0), ..Default::default() }, 1, 0);
    assert!(!deduct(&mut item, Cold::default(), 3600.0 * 0.5, true).dirty, "IL: brfalse instanceData → setDirty");
    item.instance_data = None;
    assert!(deduct(&mut item, Cold::default(), 1.0, true).dirty);
}
