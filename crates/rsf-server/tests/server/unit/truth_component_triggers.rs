use rsf_server::truth::components::apply;
use rsf_server::truth::{PrefabInfo, Prefabs};

#[test]
fn trigger_dump_records() {
    let mut prefabs = Prefabs::new([PrefabInfo { id: 7, ..Default::default() }]);
    let j = r#"{"prefabs":[{"prefabID":7,"components":[
        {"$type":"PlayerDetectionTrigger","$path":"player_check_trigger","$interestLayers":163840,"$inactiveSelf":[],"$enabled":true,
         "$colliders":[{"$type":"BoxCollider","center":{"x":0.0,"y":1.0,"z":0.0},"size":{"x":1.0,"y":1.0,"z":1.0}}]},
        {"$type":"TriggerParentExclusion","$path":"x","$interestLayers":1,"$colliders":[]},
        {"$type":"TriggerWorkbench","$path":"bench","$interestLayers":131072,"$colliders":[]}]}]}"#;
    apply(j, &mut prefabs).unwrap();
    let c = &prefabs.get(7).unwrap().components;
    assert_eq!(c.trigger("PlayerDetectionTrigger").unwrap()["$interestLayers"], 163840);
    assert!(c.trigger("TriggerParentExclusion").is_some());
    assert!(c.trigger("TriggerWorkbench").is_some());
    assert!(c.parent_triggers.is_empty());
    assert!(c.workbench_trigger.is_none());
}
