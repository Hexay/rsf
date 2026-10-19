use crate::gather::pins::SpawnPins;

fn load(json: &str) -> SpawnPins {
    let path = std::env::temp_dir().join(format!("rsf-pins-{}-{}.json", std::process::id(), json.len()));
    std::fs::write(&path, json).unwrap();
    let pins = SpawnPins::load(&path).unwrap();
    _ = std::fs::remove_file(&path);
    pins
}

#[test]
fn pins_bare_list_is_spots_only() {
    let mut p = load(r#"[{"node":7,"pos":[1,2,3],"rot":[0,90,0]},{"node":7,"pos":[4,5,6],"rot":[0,0,0]}]"#);
    assert!(!p.pins_world());
    assert_eq!(p.take(7).map(|s| s.pos), Some([1.0, 2.0, 3.0]));
    assert_eq!(p.take(7).map(|s| s.pos), Some([4.0, 5.0, 6.0]));
    assert!(p.take(7).is_none());
}

#[test]
fn pins_file_carries_world_and_gone() {
    let mut p = load(
        r#"{"spots":[{"node":1,"pos":[0,0,0],"rot":[0,0,0]}],
            "world":[{"uid":5985,"prefab":3006540952,"path":"hemp","pos":[-109.3,6.4,128.3],"rot":[0,10,0]},
                     {"uid":7087,"prefab":3006540952,"pos":[1,2,3],"rot":[0,0,0],"at":62.1}],
            "gone":[1627]}"#,
    );
    assert!(p.pins_world());
    assert!(p.take(1).is_some());
    assert_eq!(p.world.len(), 2);
    assert_eq!((p.world[0].uid, p.world[0].at), (5985, None));
    assert_eq!(p.world[1].at, Some(62.1));
    assert_eq!(p.gone, vec![1627]);
}
