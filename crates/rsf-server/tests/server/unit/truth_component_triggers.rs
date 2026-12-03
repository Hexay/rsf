use bevy_ecs::prelude::*;
use rsf_server::entity::trigger_port::prefab_layers;
use rsf_server::entity::{NetId, Networkable};
use rsf_server::truth::components::apply;
use rsf_server::truth::triggers::{TriggerRefs, resolve_refs as resolve};
use rsf_server::truth::{PrefabInfo, Prefabs};

#[test]
fn trigger_dump_records() {
    let mut prefabs = Prefabs::new([PrefabInfo { id: 7, ..Default::default() }]);
    let j = r#"{"prefabs":[{"prefabID":7,"$rootScale":{"x":1.0,"y":1.0,"z":1.0},"components":[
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

fn turret(id: u32, path: &str, refs: serde_json::Value) -> PrefabInfo {
    PrefabInfo { id, path: path.into(), trigger_refs: TriggerRefs::parse(&refs), ..Default::default() }
}

#[test]
fn prefab_layers_from_truth() {
    let mut prefabs = Prefabs::new([
        turret(7, "a/turret.prefab", serde_json::json!({"targetTrigger": "TargetTrigger:TargetDetection"})),
        turret(8, "a/vendor.prefab", serde_json::json!({"targetTrigger": null})),
    ]);
    apply(r#"{"prefabs":[{"prefabID":7,"$rootScale":{"x":1.0,"y":1.0,"z":1.0},"components":[
        {"$type":"TargetTrigger","$path":"Server/TargetDetection","$interestLayers":133120,"$colliders":[]}]}]}"#, &mut prefabs).unwrap();
    resolve(&mut prefabs).unwrap();
    let mut world = World::new();
    world.insert_resource(prefabs);
    let net = |prefab_id| Networkable { id: NetId(prefab_id as u64), prefab_id, group: None, creation_frame: 0 };
    let (a, b) = (world.spawn(net(7)).id(), world.spawn(net(8)).id());
    assert_eq!(prefab_layers(&world, a, "targetTrigger"), Some(133_120));
    assert_eq!(prefab_layers(&world, a, "myTrigger"), None);
    assert_eq!(prefab_layers(&world, b, "targetTrigger"), None, "a null reference: no trigger");
}

#[test]
fn missing_trigger_record_fails_the_load() {
    let mut prefabs = Prefabs::new([turret(7, "a/turret.prefab", serde_json::json!({"targetTrigger": "TargetTrigger:TargetDetection"}))]);
    apply(r#"{"prefabs":[{"prefabID":7,"$rootScale":{"x":1.0,"y":1.0,"z":1.0},"components":[]}]}"#, &mut prefabs).unwrap();
    let err = resolve(&mut prefabs).unwrap_err().to_string();
    assert!(err.contains("a/turret.prefab targetTrigger = TargetTrigger:TargetDetection"), "{err}");
}

#[test]
fn missing_root_scale_fails_the_load() {
    let mut prefabs = Prefabs::new([PrefabInfo { id: 7, ..Default::default() }]);
    apply(r#"{"prefabs":[{"prefabID":7,"components":[]}]}"#, &mut prefabs).unwrap();
    let j = r#"{"prefabs":[{"prefabID":7,"components":[{"$type":"TriggerHurtEx","$path":"damage","$interestLayers":1,"$colliders":[]}]}]}"#;
    let err = apply(j, &mut prefabs).unwrap_err().to_string();
    assert!(err.contains("prefab 7 has triggers but no $rootScale"), "{err}");
}
