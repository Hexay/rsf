use rsf_physics::{quat, v3};
use rsf_server::truth::prefab_attributes::*;
use serde_json::Value;

const JSON: &str = r#"{"prefabs":[{"path":"assets/a.prefab","prefabID":42,"attributes":{
    "Socket_Base":[
      {"$type":"Socket_Specific","$hierachyName":"root/s1","$localName":"s1","$localPosition":{"x":1.5,"y":0.0,"z":-0.0},
       "$localRotation":{"x":0.0,"y":0.0,"z":0.0,"w":1.0},"$localScale":{"x":1.0,"y":1.0,"z":1.0},
       "$worldPosition":{"x":1.5,"y":0.0,"z":0.0},"$worldRotation":{"x":0.0,"y":0.7071068,"z":0.0,"w":0.7071068},
       "$worldForward":{"x":1.0,"y":0.0,"z":0.0},"female":true},
      {"$type":"Socket_Base","$hierachyName":"root/s2","$localName":"s2"}],
    "Construction":[{"$type":"Construction","$hierachyName":"root","$localName":"root"}]}}]}"#;

#[test]
fn prefab_attributes_find_by_indexed_type_in_order() {
    let t = PrefabAttributes::from_json(JSON).unwrap();
    let s = t.find(42, "Socket_Base");
    assert_eq!(s.len(), 2);
    assert_eq!(s[0].type_name, "Socket_Specific");
    assert_eq!(s[0].hierachy_name, "root/s1");
    assert_eq!(s[0].local_position, v3(1.5, 0.0, -0.0));
    assert_eq!(s[0].world_rotation.y, 0.707_106_8);
    assert_eq!(s[0].fields["female"], Value::Bool(true));
    assert_eq!(s[1].local_name, "s2");
    assert_eq!(s[1].world_rotation, quat(0.0, 0.0, 0.0, 1.0));
    assert_eq!(t.find_first(42, "Construction").unwrap().hierachy_name, "root");
    assert!(t.find(42, "DecorComponent").is_empty());
    assert!(t.find(43, "Socket_Base").is_empty());
    assert_eq!(t.prefab_ids().collect::<Vec<_>>(), [42]);
}
