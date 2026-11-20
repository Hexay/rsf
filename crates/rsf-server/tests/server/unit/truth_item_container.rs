use rsf_server::truth::item_container::*;
use serde_json::{Map, Value};

#[test]
fn reads_the_water_jug_and_the_ak() {
    let jug: Vec<Map<String, Value>> = serde_json::from_str(
        r#"[{"$type":"ItemModConsumeContents"},
        {"$type":"ItemModContainerRads","availableSlots":[],"capacity":1,"containerFlags":"SingleType",
         "containerVolume":0,"defaultContents":[{"amount":500.0,"itemDef":"item:water"}],
         "maxStackSize":5000,"onlyAllowedContents":"Liquid","onlyAllowedItemType":null,"validItemWhitelist":[]},
        {"$type":"ItemModEntity"}]"#,
    )
    .unwrap();
    let d = parse(&jug, &[]).unwrap();
    assert_eq!((d.capacity, d.max_stack_size, d.flags, d.allowed_contents), (1, 5000, 8, 2));
    assert_eq!(d.default_contents, vec![("water".to_owned(), 500)]);
    assert!(d.before_entity);
    let order = ["ItemModEntity".to_owned(), "ItemModContainerRads".to_owned()];
    assert!(!parse(&jug, &order).unwrap().before_entity);
    let ak: Vec<Map<String, Value>> = serde_json::from_str(
        r#"[{"$type":"ItemModEntity"},{"$type":"ItemModContainer","capacity":4,
        "availableSlots":["Barrel","Silencer","Scope","UnderBarrel","Magazine","InternalTargeting"],
        "containerFlags":"ShowSlotsOnIcon, NoBrokenItems","onlyAllowedContents":"Generic","defaultContents":[]}]"#,
    )
    .unwrap();
    let d = parse(&ak, &[]).unwrap();
    assert_eq!((d.flags, d.available_slots.clone()), (96, vec![2, 4, 8, 16, 32, 128]));
    assert!(!d.before_entity);
}

#[test]
fn reads_a_cassette_recorders_cassettes() {
    let rec: Vec<Map<String, Value>> = serde_json::from_str(
        r#"[{"$type":"ItemModCassetteContainer","CassetteItems":["item:cassette","item:cassette.medium"],
        "capacity":1,"containerFlags":"SingleType, ShowSlotsOnIcon","onlyAllowedItemType":null}]"#,
    )
    .unwrap();
    assert_eq!(parse(&rec, &[]).unwrap().cassette_items, vec!["cassette", "cassette.medium"]);
}
