use std::path::PathBuf;

use rsf_physics::v3;
use rsf_server::truth::ballista_nodes::*;
use serde_json::Value;
use crate::math::unity::transform;

#[test]
fn parses_nodes_refs_and_collider() {
    let c: Value = serde_json::from_str(
        r#"{"$type": "BallistaNodes",
            "transforms": {"yawTransform": "", "pitchTransform": "Yaw/motion", "muzzle": null,
                           "leftSideCheckPositions": ["Yaw", "missing"]},
            "areaChecks": [{"center": {"x": 1, "y": 2, "z": 3}, "extents": {"x": 0.5, "y": 0.5, "z": 0.5}}],
            "playerServerCollider": {"$path": "Yaw", "localCenter": {"x": 0, "y": 0, "z": 0},
                                     "radius": 0.45, "height": 1.63, "direction": 1, "layer": 15, "enabled": false},
            "nodes": [
              {"path": "", "parent": null, "localPosition": {"x": 0, "y": 0, "z": 0},
               "localRotation": {"x": 0, "y": 0, "z": 0, "w": 1}, "localScale": {"x": 1, "y": 1, "z": 1}},
              {"path": "Yaw", "parent": "", "localPosition": {"x": 0, "y": 1, "z": 0},
               "localRotation": {"x": 0, "y": 0, "z": 0, "w": 1}, "localScale": {"x": 1, "y": 1, "z": 1}},
              {"path": "Yaw/motion", "parent": "Yaw", "localPosition": {"x": 0, "y": 0, "z": 2},
               "localRotation": {"x": 0, "y": 0, "z": 0, "w": 1}, "localScale": {"x": 1, "y": 1, "z": 1}}]}"#,
    )
    .unwrap();
    let n = parse(&c).unwrap();
    assert_eq!((n.yaw, n.pitch, n.muzzle), (Some(0), Some(2), None));
    assert_eq!(n.left_side_checks, vec![1]);
    assert_eq!(n.nodes[2].parent, Some(1));
    assert_eq!(transform::world_position(&n.chain(2)), v3(0.0, 1.0, 2.0));
    let k = n.player_collider.unwrap();
    assert_eq!((k.node, k.layer, k.enabled), (1, 15, false));
    assert_eq!(n.area_checks.len(), 1);
}

fn truth_dir() -> PathBuf {
    std::env::var_os("RSF_TRUTH").map_or_else(
        || PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../", "out/truth/26139947")),
        PathBuf::from,
    )
}

/// (prefab id, yaw path suffix, pitch path suffix, area checks, side checks per side, cannon)
const GUNS: [(u32, &str, &str, usize, usize, bool); 5] = [
    (3846181207, "", "pelvis", 0, 0, false),
    (1853547378, "", "motion", 3, 2, false),
    (2936999800, "", "motion", 3, 0, true),
    (4179234465, "", "motion", 3, 0, true),
    (3181101008, "mortarBaseRot", "mortarBase", 0, 2, true),
];

#[test]
#[ignore = "needs out/truth/26139947 (or RSF_TRUTH)"]
fn every_gun_prefab_has_its_nodes() {
    let truth = crate::truth::load(&truth_dir()).unwrap();
    for (id, yaw, pitch, areas, sides, cannon) in GUNS {
        let info = truth.prefabs.get(id).unwrap();
        let n = info.components.ballista.as_ref().unwrap_or_else(|| panic!("{id}: no BallistaNodes"));
        let path = |i: Option<usize>| n.nodes[i.unwrap()].path.clone();
        assert!(path(n.yaw).ends_with(yaw), "{id} yaw {}", path(n.yaw));
        assert!(path(n.pitch).ends_with(pitch), "{id} pitch {}", path(n.pitch));
        assert!(path(n.eye).ends_with("eyePos") && n.eye_center == n.eye, "{id} eye {}", path(n.eye));
        for i in [n.muzzle, n.mount_anchor, n.left_ground_check, n.right_ground_check] {
            assert!(i.is_some(), "{id}");
        }
        assert_eq!(cannon, n.fire_point.is_some() && n.middle_ground_check.is_some(), "{id}");
        assert_eq!((n.area_checks.len(), n.left_side_checks.len(), n.right_side_checks.len()), (areas, sides, sides), "{id}");
        let k = n.player_collider.as_ref().unwrap();
        assert_eq!((k.layer, k.enabled, k.direction), (15, false, 1), "{id}");
        for (i, node) in n.nodes.iter().enumerate() {
            assert!(node.parent.is_none_or(|p| p < i), "{id} {}", node.path);
            assert!(node.local.scale.x > 0.0 && node.local.scale.y > 0.0 && node.local.scale.z > 0.0);
        }
        // The node chain composes to the mount anchor MountPoints dumped in root space.
        let (anchor, _) = info.components.mount.as_ref().unwrap().anchor.unwrap();
        let got = transform::world_position(&n.chain(n.mount_anchor.unwrap()));
        assert!((got - anchor).length() < 1e-5, "{id}: {got:?} vs {anchor:?}");
    }
}
