#[test]
fn arm_fields_parse_resources_in_order() {
    let v: serde_json::Value = serde_json::from_str(
        r#"{"yaw1":-4.0,"yaw2":132.3,"turnSpeed":0.05,"resourceProductionTickRate":1.0,"timeForFullResources":120.0,
        "resourcesToMine":[{"amount":100.0,"itemDef":"item:hq.metal.ore"},{"amount":2000.0,"itemDef":"item:sulfur.ore"}]}"#,
    )
    .unwrap();
    let a = rsf_server::truth::excavator::parse_arm(&v, &["ExcavatorArm".into()]).unwrap();
    assert_eq!(a.resources_to_mine, vec![("hq.metal.ore".into(), 100.0), ("sulfur.ore".into(), 2000.0)]);
    assert_eq!((a.yaw2, a.turn_speed, a.resource_production_tick_rate), (132.3, 0.05, 1.0));
    assert_eq!(rsf_server::truth::excavator::parse_engine(&v, &["DieselEngine".into()]), Some(120.0));
}
