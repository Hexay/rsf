use rsf_physics::{Geom, Quat, v3};

use rsf_server::combat::corpse_box::*;

#[test]
fn primary_box_doubles_and_skips_rooted_colliders() {
    let json = r#"{"prefabs": [
        {"prefabID": 1, "layer": 9, "hasCollider": false,
         "primaryBox": {"m_Center": {"x": 0.0, "y": 0.02, "z": 0.0}, "m_Size": {"x": 0.1, "y": 0.15, "z": 0.4}}},
        {"prefabID": 2, "layer": 9, "hasCollider": true,
         "primaryBox": {"m_Center": {"x": 0.0, "y": 0.0, "z": 0.0}, "m_Size": {"x": 1.0, "y": 1.0, "z": 1.0}}},
        {"prefabID": 3, "layer": 9, "hasCollider": false, "primaryBox": null}]}"#;
    let m = parse(json).unwrap();
    assert_eq!(m.len(), 1);
    let b = m[&1];
    assert_eq!((b.half, b.layer), (v3(0.1, 0.15, 0.4), 9), "size × 2, halved");
    let c = b.collider(v3(1.0, 2.0, 3.0), Quat::IDENTITY, 7);
    let Geom::Box(o) = c.geom else { panic!("box") };
    assert_eq!((o.center, c.owner), (v3(1.0, 2.02, 3.0), 7));
}
