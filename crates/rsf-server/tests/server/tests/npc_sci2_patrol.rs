//! What bounds a Gen2 scientist's walk: its `NpcZone`, and the doors it opens. Points and distances are
//! det-critters': scientist 24540 at frame 161, 24510 at 179 and 180.

use rsf_ai::sense::zone::ZoneComponent;
use rsf_proto::generated::protobuf::{PrefabData, VectorData};
use serde_json::json;

use super::base_harness::*;
use super::building::id_of;
use super::privilege::entity;
use crate::base::door_model::DoorState;
use crate::base::flags::OPEN;
use crate::entity::Transform;
use crate::npc::sci2::{doors, zones};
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
    assert!(!c.is_point_inside_zone(&all, [167.756_33, 26.267_162, 1_342.189_3]), "ours' top point, on the stairs");
    assert!(c.is_point_inside_zone(&all, [161.301_71, 27.166_68, 1_338.951_3]), "the point vanilla walks to");
}

#[test]
fn a_scientist_opens_an_npc_door_within_twice_the_trigger_size() {
    let (mut b, f) = base(0.0, 0.0, 85);
    let (d, _) = door(&mut b, &f);
    let e = entity(&b, id_of(&d)).unwrap();
    let walker = b.player();
    let w = b.h.sim.world_mut();
    let at = w.get::<Transform>(e).unwrap().position;
    let mut walk_to = |dist: f32, npc: bool| {
        w.get_mut::<DoorState>(e).unwrap().can_npc_open = npc;
        w.get_mut::<Transform>(walker).unwrap().position = crate::math::Vec3 { x: at.x + dist, ..at };
        assert!(!doors::try_open_doors(w, walker, false), "canOpenDoors off");
        let opened = doors::try_open_doors(w, walker, true);
        assert_eq!(opened, crate::base::flags::get(w, e) & OPEN != 0);
        opened
    };
    assert!(!walk_to(2.988, false), "a door no NPC may open");
    assert!(!walk_to(3.038, true), "too far (24510 at frame 179)");
    assert!(walk_to(2.988, true), "24510 at frame 180");
}
