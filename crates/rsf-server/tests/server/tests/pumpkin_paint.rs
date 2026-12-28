//! A carvable pumpkin takes a drawing on its one paintable source, and none past it.

use serde_json::json;

use super::car_lift_car::{id, spawn};
use super::damage_fixture::Fight;
use super::held_tools::{call, content_with};
use crate::deployable::signs::state::SignState;
use crate::math::Vec3;

const PUMPKIN: u32 = 0x7712_0001;
/// A 1 x 1 PNG.
const PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 0x0d, 0x49, 0x48, 0x44, 0x52, 0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0, 0, 0, 0x90,
    0x77, 0x53, 0xde, 0, 0, 0, 0x0c, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0xf8, 0xcf, 0xc0, 0, 0, 3, 1, 1, 0, 0xc9, 0xfe, 0x92, 0xef,
    0, 0, 0, 0, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];

fn drawing(frame: i32) -> Vec<u8> {
    let mut args = frame.to_le_bytes().to_vec();
    args.extend((PNG.len() as u32).to_le_bytes());
    args.extend(PNG);
    args
}

#[test]
fn a_pumpkin_is_drawn_on_its_paintable_source() {
    let mut f = Fight::with(content_with(|entities, components| {
        let zero = json!({"x": 0.0, "y": 0.0, "z": 0.0});
        components.push(json!({"prefabID": PUMPKIN, "$rootScale": {"x": 1.0, "y": 1.0, "z": 1.0}, "components": [],
            "bounds": {"center": zero, "extents": {"x": 0.29, "y": 0.33, "z": 0.29}}}));
        entities.push(json!({"prefabID": PUMPKIN, "path": "assets/test/carvable.pumpkin.prefab", "flags": 0, "type": "CarvablePumpkin",
            "typeChain": ["CarvablePumpkin", "BaseOven", "StorageContainer", "DecayEntity", "BaseCombatEntity", "BaseEntity"],
            "fields": {"startHealth": 50.0, "inventorySlots": 1, "isLootable": true, "allowedContents": "Generic",
                "onlyAcceptCategory": "All", "panelName": "lantern", "paintableSources": [null]}}));
    }));
    let at = Vec3::new(f.a_pos.x, f.a_pos.y, f.a_pos.z + 1.0);
    let w = f.h.sim.world_mut();
    let pumpkin = spawn(w, PUMPKIN, at, None);
    let net = id(w, pumpkin);
    let drawn = |f: &Fight| f.h.sim.world().get::<SignState>(pumpkin).and_then(|s| s.0.texture_ids.clone());
    call(&mut f, net, "CarvablePumpkin.UpdateSign", drawing(1));
    assert!(drawn(&f).is_none_or(|t| t.iter().all(|&crc| crc == 0)), "it has one source");
    f.wait(0.3);
    call(&mut f, net, "CarvablePumpkin.UpdateSign", drawing(0));
    let crc = rsf_deploy::file_storage::crc(PNG, rsf_deploy::file_storage::Kind::Png);
    assert_eq!(drawn(&f), Some(vec![crc]));
}
