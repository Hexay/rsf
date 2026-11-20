use rsf_server::gather::stream_pins::*;

fn pins() -> StreamPins {
    serde_json::from_str(
        r#"{"lookups":[{"at":1.0,"name":"a"},{"at":1.05,"name":"b"},{"at":3.0,"name":"a"}],
            "despawns":[{"prefab":7,"pos":[0,0,0],"at":10.0,"life":32.0},
                        {"prefab":7,"pos":[5,0,0],"at":10.0,"life":0.01}]}"#,
    )
    .unwrap_or_default()
}

#[test]
fn a_lookup_takes_the_nearest_matching_effect_in_its_window() {
    let mut p = pins();
    let opts = ["a".to_string(), "c".to_string()];
    assert_eq!(p.take_lookup(1.04, 0.1, &opts).as_deref(), Some("a"));
    assert_eq!(p.take_lookup(1.04, 0.1, &opts), None, "b is no option, the next a is out of the window");
    assert_eq!(p.take_lookup(3.0, 0.1, &["b".to_string(), "a".to_string()]).as_deref(), Some("a"));
}

#[test]
fn a_despawn_pin_only_lengthens_the_nominal_timer() {
    let mut p = pins();
    assert_eq!(p.take_despawn(7, [0.3, 0.0, 0.0], 10.2, 30.0), Some(32.0));
    assert_eq!(p.take_despawn(7, [5.0, 0.0, 0.0], 10.0, 30.0), None, "died early some other way");
    assert_eq!(p.take_despawn(7, [0.0, 0.0, 0.0], 10.0, 30.0), None, "consumed");
}

#[test]
fn an_impact_pin_matches_the_spawn_nearest_in_time() {
    let mut p: StreamPins = serde_json::from_str(
        r#"{"impacts":[{"prefab":7,"pos":[0,0,0],"at":10.0,"signals":[[10.3,"0.34"]]},
                       {"prefab":7,"pos":[0.3,0,0],"at":10.3,"signals":[]}]}"#,
    )
    .unwrap();
    let signals = |p: Option<(ImpactPin, bool)>| p.map(|p| p.0.signals);
    assert_eq!(signals(p.take_impacts(7, 0, [0.2, 0.0, 0.0], 10.25)), Some(vec![]));
    assert!(p.take_impacts(8, 0, [0.0, 0.0, 0.0], 10.0).is_none(), "other prefab");
    assert!(p.take_impacts(7, 0, [5.0, 0.0, 0.0], 10.0).is_none(), "out of range");
    assert_eq!(signals(p.take_impacts(7, 0, [0.0, 0.0, 0.0], 10.01)), Some(vec![(10.3, "0.34".to_string())]));
    assert!(p.take_impacts(7, 0, [0.0, 0.0, 0.0], 10.0).is_none(), "consumed");
}

#[test]
fn a_spill_matches_impact_bodies_by_item_in_order_and_merges_by_time() {
    let mut p: StreamPins = serde_json::from_str(
        r#"{"impacts":[{"uid":4,"prefab":7,"itemid":2,"pos":[2,0,0],"at":10.01,"signals":[]},
                       {"uid":5,"prefab":7,"itemid":1,"pos":[0,0,3],"at":10.0,"signals":[]},
                       {"uid":6,"prefab":7,"itemid":2,"pos":[0,2,0],"at":10.0,"signals":[]},
                       {"uid":3,"prefab":7,"pos":[0,3,0],"at":10.0,"signals":[]}],
            "merges":[{"at":10.2,"from":6,"into":9,"from_fresh":true,"into_fresh":false},
                      {"at":10.4,"from":5,"into":9,"from_fresh":true,"into_fresh":false}]}"#,
    )
    .unwrap();
    let uid = |p: Option<(ImpactPin, bool)>| p.map(|p| (p.0.uid, p.1));
    assert_eq!(uid(p.take_impacts(7, 2, [0.0, 0.0, 0.0], 10.03)), Some((6, true)), "the burst's first");
    assert_eq!(uid(p.take_impacts(7, 2, [0.0, 0.0, 0.0], 10.03)), Some((4, true)));
    assert!(p.take_impacts(7, 2, [0.0, 0.0, 1.8], 10.0).is_none(), "beyond 1 m: another item, or none known");
    assert_eq!(uid(p.take_impacts(7, 3, [0.0, 0.0, 3.5], 10.0)), Some((5, false)), "within 1 m any item");
    assert!(p.take_merges(10.1).is_empty());
    assert_eq!(p.take_merges(10.3).iter().map(|m| m.from).collect::<Vec<_>>(), vec![6]);
    assert_eq!(p.take_merges(11.0).iter().map(|m| m.from).collect::<Vec<_>>(), vec![5]);
}
