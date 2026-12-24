//! What bounds a Gen2 scientist's walk: its `NpcZone`. Points are det-critters' at frame 161 (scientist 24540).

use rsf_ai::sense::zone::ZoneComponent;
use rsf_proto::generated::protobuf::{PrefabData, VectorData};
use serde_json::json;

use crate::npc::sci2::zones;
use crate::truth::npc_zones::NpcZones;

const RIG: u32 = 77;

#[test]
fn a_point_below_the_scientists_floor_is_outside_its_zone() {
    let link = |y: f32| json!({"pos": [0.0, y, 0.0], "rot": [0.0, 0.0, 0.0, 1.0], "scale": [1.0, 1.0, 1.0], "active": true});
    let zone = |y: f32| json!({"chain": [link(5.0), link(y)], "center": [0.0, 1.0, 0.0], "extents": [22.0, 1.5, 47.0]});
    let text = json!({"prefabs": [{"path": "rig", "prefabID": RIG, "zones": [zone(22.645), zone(27.2)]}]}).to_string();
    let rig = PrefabData {
        id: RIG,
        position: VectorData { x: 176.964, y: 0.0, z: 1346.405 },
        rotation: VectorData { x: 0.0, y: 54.35, z: 0.0 },
        scale: VectorData { x: 1.0, y: 1.0, z: 1.0 },
        ..Default::default()
    };
    let all = zones::build(&[rig], &NpcZones::from_json(&text).unwrap());
    let mut c = ZoneComponent::default();
    c.init_shared(&all, [163.638, 27.196 + 0.9, 1342.231]);
    assert_eq!(c.zone, Some(1));
    assert!(!c.is_point_inside_zone(&all, [167.756_33, 26.267_162, 1342.189_3]), "ours' top point, on the stairs");
    assert!(c.is_point_inside_zone(&all, [161.301_71, 27.166_68, 1338.951_3]), "the point vanilla walks to");
}
