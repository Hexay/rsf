//! `Deployer.DoDeploy` of what extra.json has no record of: its `Deployable` comes from prefabattributes.json.

use serde_json::json;

use super::base_fixture::*;
use super::base_harness::*;
use super::base_lock::deploy_lock_packets;
use super::building::id_of;
use super::building_harness::Builder;
use super::privilege::entity;
use crate::base::slots::{CENTER_DECORATION, LOWER_CENTER_DECORATION, UPPER_MODIFIER, get_slot};
use crate::building::defs::BuildingDefs;
use crate::truth::Prefabs;
use crate::truth::prefab_attributes::PrefabAttributes;

const FX: &str = "assets/prefabs/locks/keypad/effects/lock-code-deploy.prefab";

/// The code lock as a deployable of `slot`, known from the attributes alone.
fn only_in_attributes(b: &mut Builder, slot: &str) {
    let v = json!({"x": 0.0, "y": 0.0, "z": 0.0});
    let q = json!({"x": 0.0, "y": 0.0, "z": 0.0, "w": 1.0});
    let row = json!({"$type": "Deployable", "$hierachyName": "", "$localName": "", "$worldPosition": v, "$worldRotation": q,
        "$worldForward": v, "$localPosition": v, "$localRotation": q, "$localScale": v,
        "toSlot": true, "slot": slot, "placeEffect": FX});
    let file = json!({"prefabs": [{"prefabID": CODE_LOCK, "path": "", "attributes": {"Deployable": [row]}}]});
    let w = b.h.sim.world_mut();
    w.resource_mut::<Prefabs>().attributes = PrefabAttributes::from_json(&file.to_string()).unwrap().into();
    w.resource_mut::<BuildingDefs>().extra.deployables.clear();
}

/// The three on a door: a closer, a wreath, a knocker.
#[test]
fn a_door_takes_a_closer_a_wreath_and_a_knocker_into_their_own_slots() {
    for (name, slot) in [("UpperModifier", UPPER_MODIFIER), ("CenterDecoration", CENTER_DECORATION), ("LowerCenterDecoration", LOWER_CENTER_DECORATION)] {
        let (mut b, f) = base(0.0, 0.0, 85);
        let (d, out) = door(&mut b, &f);
        let id = id_of(&d);
        stand(&mut b, 1, out);
        let prefab = entity(&b, id).and_then(|e| b.h.sim.world().get::<crate::entity::Networkable>(e)).unwrap().prefab_id;
        let fields = b.h.sim.world_mut().resource_mut::<Prefabs>().into_inner().get_mut(prefab).unwrap().fields.base.door.as_mut().unwrap();
        (fields.can_take_closer, fields.can_take_knocker) = (true, true);
        only_in_attributes(&mut b, name);
        let (child, ps) = deploy_lock_packets(&mut b, "lock.code", CODE_LOCK, id);
        assert_eq!(effects(&ps, &b), [FX], "{name}");
        assert_eq!(child.parent.as_deref().unwrap().uid.0, id);
        let w = b.h.sim.world();
        assert_eq!(get_slot(w, entity(&b, id).unwrap(), slot), entity(&b, id_of(&child)), "{name}");
        assert_eq!(b.amount(1_159_991_980), 0, "the item is used");
    }
}
