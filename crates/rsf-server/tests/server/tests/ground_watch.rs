//! `GroundWatch` + `DestroyOnGroundMissing` on the building fixture: a cupboard watching the
//! foundation under it survives a neighbour check while the foundation stands and dies, in the
//! building cycle after, once the foundation is gone.

use std::sync::Arc;
use std::time::Duration;

use bevy_ecs::prelude::*;
use rsf_physics::v3;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::ParentInfo;

use super::building::{builder, foundation, id_of};
use super::privilege::cupboard;
use super::privilege_fixture::CUPBOARD;
use crate::building::BuildingDefs;
use crate::building::ground_watch::{GroundWatchDef, GroundWatchSet, on_physics_neighbour_changed, parse};
use crate::entity::saved::Restored;
use crate::entity::{NetId, NetIndex};

/// `Layers.Construction | World` (a bed's `GroundWatch.layers` minus Deployed).
const GROUND: i32 = 2_097_152 | 65_536;

fn at(w: &World, id: u64) -> Option<Entity> {
    w.resource::<NetIndex>().0.get(&NetId(id)).copied()
}

fn watch_its_ground(w: &mut World) {
    let watch = GroundWatchDef {
        point: v3(0.0, 0.0, 0.0),
        layers: GROUND,
        radius: 0.1,
        need_building_block: false,
        need_only_one_area_check: false,
        whitelist: Vec::new(),
    };
    let set = GroundWatchSet { watches: vec![watch], destroy: true };
    w.resource_mut::<BuildingDefs>().ground.insert(CUPBOARD, Arc::new(set));
}

#[test]
fn a_cupboard_dies_with_the_foundation_under_it() {
    let mut b = builder(1.5, 0.0, &[]);
    b.give_main("wood", 300);
    let f = foundation(&mut b);
    let (tc, _) = cupboard(&mut b, &f);
    let w = b.h.sim.world_mut();
    watch_its_ground(w);
    let tce = at(w, tc).unwrap();
    on_physics_neighbour_changed(w, tce);
    assert!(at(b.h.sim.world(), tc).is_some(), "a grounded cupboard died");
    let w = b.h.sim.world_mut();
    let fe = at(w, id_of(&f)).unwrap();
    crate::melee::on_died(w, fe, &crate::combat::hit::HitInfo::default());
    b.h.advance(Duration::from_millis(200));
    assert!(at(b.h.sim.world(), tc).is_none(), "the cupboard outlived its foundation");
}

/// A target dummy nested in its stand has its parent only in its record.
#[test]
fn a_child_known_by_its_record_needs_no_ground() {
    let mut b = builder(1.5, 0.0, &[]);
    b.give_main("wood", 300);
    let f = foundation(&mut b);
    let (tc, _) = cupboard(&mut b, &f);
    let w = b.h.sim.world_mut();
    let tce = at(w, tc).unwrap();
    let mut record = w.entity_mut(tce).take::<Restored>().unwrap_or_else(|| Restored(Default::default()));
    record.0.parent = Some(Box::new(ParentInfo { uid: NetworkableId(id_of(&f)), bone: 0 }));
    w.entity_mut(tce).insert(record);
    watch_its_ground(w);
    w.resource_mut::<BuildingDefs>().ground.entry(CUPBOARD).and_modify(|s| Arc::make_mut(s).watches[0].point = v3(0.0, 50.0, 0.0));
    on_physics_neighbour_changed(w, tce);
    assert!(at(w, tc).is_some(), "a parented one died without ground");
}

#[test]
fn parses_a_baked_ground_watch_into_root_space() {
    let j = serde_json::json!([{
        "pos": [0.0, 1.0, 0.0], "rot": [0.0, 0.0, 0.0, 1.0], "scale": [2.0, 2.0, 2.0],
        "fields": { "groundPosition": {"x": 0.5, "y": 0.0, "z": 0.0}, "layers": {"m_Bits": 136314880},
                    "radius": 0.1, "needBuildingBlock": 1, "needOnlyOneAreaCheckValid": 0, "whitelist": [] }
    }]);
    let g = &parse(&j)[0];
    assert_eq!((g.point, g.layers, g.need_building_block), (v3(1.0, 1.0, 0.0), 136_314_880, true));
}
