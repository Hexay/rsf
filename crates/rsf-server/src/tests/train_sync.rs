//! A train engine's sync vars (`vehicle::engine::train::store_syncs`): fuel and car count go out
//! packed 0.0333 s later, `LinedUpToUnloadSync` at once as `SyncVar`; the auto-saved bytes follow.

use rsf_net::Packet;
use serde_json::{Value, json};

use super::damage_fixture::{Fight, truth_files};
use super::harness::packets;
use crate::entity::sync_vars;
use crate::math::Vec3;
use crate::sim::Content;
use crate::vehicle::engine::train::store_syncs;

const WORKCART: u32 = 1_234_567_011;

fn content() -> Content {
    let mut files = truth_files();
    let mut e: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    e.push(json!({"prefabID": WORKCART, "path": "assets/content/vehicles/trains/workcart/workcart.entity.prefab",
        "type": "TrainEngine", "typeChain": ["TrainEngine", "TrainCar", "BaseVehicle", "BaseMountable", "BaseCombatEntity", "BaseEntity"],
        "fields": {}}));
    files[1] = Value::Array(e).to_string();
    Content { truth: crate::truth::parse(&files).unwrap(), ..Default::default() }
}

#[test]
fn fuel_and_cars_go_packed_and_lined_up_goes_at_once() {
    let mut f = Fight::with(content());
    let at = Vec3::new(f.a_pos.x + 3.0, f.a_pos.y, f.a_pos.z);
    let w = f.h.sim.world_mut();
    let e = crate::entity::spawn::spawn_prefab(w, WORKCART, at, Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0)).unwrap();
    let net = w.get::<crate::entity::Networkable>(e).unwrap().id.0;
    f.wait(0.1);
    let w = f.h.sim.world_mut();
    store_syncs(w, e, [0, 0, 0], [40, 1, 0]);
    store_syncs(w, e, [40, 1, 0], [40, 1, 1]);
    assert_eq!(sync_vars::bytes(w, e).unwrap(), [40, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0]);
    let out = packets(&f.wait(0.1), 1);
    let single: Vec<_> = out.iter().filter_map(|p| match p { Packet::SyncVar(s) if s.entity == net => Some(s), _ => None }).collect();
    assert_eq!(single.len(), 1);
    assert_eq!((single[0].var, single[0].value.as_slice()), (2, &1i32.to_le_bytes()[..]));
    let packed: Vec<_> = out.iter().filter_map(|p| match p { Packet::PackedSyncVar(s) if s.entity == net => Some(s), _ => None }).collect();
    assert_eq!(packed.len(), 1);
    assert_eq!(packed[0].mask, 3);
    assert_eq!(packed[0].values, [40, 0, 0, 0, 1, 0, 0, 0]);
}
