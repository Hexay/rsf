use rsf_server::truth::triggers::MonumentTriggers;

#[test]
fn monument_triggers_by_prefab_id() {
    let m = MonumentTriggers::from_json(r#"{"failed":[],"scanned":1,"prefabs":[{"prefabID":9,"path":"m/radtown.prefab",
        "$rootScale":{"x":1.0,"y":2.0,"z":1.0},
        "triggers":[{"$type":"TriggerRadiation","$path":"rad","$interestLayers":131072,"$entity":null,"$colliders":[]}]}]}"#)
    .unwrap();
    let p = m.get(9).unwrap();
    assert_eq!((p.path.as_str(), p.root_scale.y, p.triggers[0].ty.as_str()), ("m/radtown.prefab", 2.0, "TriggerRadiation"));
    assert!(m.get(10).is_none());
    assert!(MonumentTriggers::from_json(r#"{"failed":["m/x.prefab"],"prefabs":[]}"#).is_err(), "a monument that didn't load");
}
