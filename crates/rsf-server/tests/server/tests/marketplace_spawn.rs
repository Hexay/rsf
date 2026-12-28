//! A spawned marketplace and its terminals (vanilla: accept-marketplace-v1's end save).

use bevy_ecs::prelude::*;
use rsf_physics::quat;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::Entity as ProtoEntity;
use serde_json::json;

use super::car_lift_car::id;
use super::marketplace::{MARKET, Shop, TERMINAL};
use crate::base::flags::{self, RESERVED4};
use crate::children::ChildTemplates;
use crate::entity::bounds::StoredRotation;
use crate::entity::save::SaveInfo;
use crate::entity::saved::Restored;
use crate::entity::spawn::{create_prefab_with, finish_entity};
use crate::math::Vec3;
use crate::truth::Prefabs;
use crate::weapons::world_object::Parented;

/// `marketTerminal { marketplaceId: 7310 }`: the template's record is of the world it was dumped in.
const DUMPED: &str = "820503188e39";

/// The scene's marketplace, at (-314, 5.36, 450) turned by 180°, and its one terminal.
fn market() -> (Shop, Entity, Entity) {
    let mut s = Shop::new(0);
    let w = s.w();
    let terminal = json!({"prefabID": TERMINAL, "parent": 0, "bone": 0, "pos": [1.05699992, 1.99979973, 1.0564], "rot": [0.0, 0.0, 0.0, 1.0],
        "group": null, "saved": true, "diesWithRoot": true, "embedded": false, "save": DUMPED});
    let text = json!({"prefabs": [{"prefabID": MARKET, "children": [terminal]}]}).to_string();
    let templates = ChildTemplates::from_json(&text, w.resource::<Prefabs>()).unwrap();
    w.insert_resource(templates);
    let turn = StoredRotation::new(quat(0.0, 1.0, 0.0, 0.0));
    let m = create_prefab_with(w, None, MARKET, Vec3::new(-314.0, 5.36, 450.0), turn.euler, Vec3::new(1.0, 1.0, 1.0), turn).unwrap();
    finish_entity(w, m);
    let t = crate::children::parented_children(w, m)[0];
    (s, m, t)
}

fn saved(w: &World, e: Entity) -> ProtoEntity {
    let mut msg = w.get::<Restored>(e).unwrap().0.clone();
    crate::deployable::save(w, e, SaveInfo::disk(0.0, 0), &mut msg);
    msg
}

#[test]
fn a_spawned_marketplace_and_its_terminals_name_each_other() {
    let (mut s, m, t) = market();
    let w = s.w();
    assert_eq!(saved(w, t).market_terminal.unwrap().marketplace_id.0, id(w, m));
    assert_eq!(saved(w, m).sub_entity_list.map(|l| l.sub_entity_ids), Some(vec![NetworkableId(id(w, t))]));
    assert!(flags::has(w, t, RESERVED4), "SpawnSubEntities passes the power on");
}

#[test]
fn a_terminals_place_goes_through_the_world_and_back() {
    let (mut s, _, t) = market();
    let p = s.w().get::<Parented>(t).unwrap().local_pos;
    assert_eq!([p.x, p.y, p.z].map(f32::to_bits), [0x3f87_4c00, 0x3fff_f974, 0x3f87_3800]);
}
