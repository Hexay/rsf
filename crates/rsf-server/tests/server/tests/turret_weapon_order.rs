//! Auto turrets given their guns in one frame load them in that order (ours' clock, no lockstep).

use rsf_net::Packet;
use serde_json::{Value, json};

use super::guns_fixture::{AK, RIFLE_AMMO, gun_files, gunner_with};
use super::harness::*;
use crate::entity::Networkable;
use crate::gather::give::create;
use crate::loot::LootInventory;
use crate::math::Vec3;
use crate::sim::Content;

const TURRET: u32 = 0x7600_0012;
const RELOAD_FX: u32 = 0x7600_0013;

fn content() -> Content {
    let mut files = gun_files();
    let mut pool: Value = serde_json::from_str(&files[0]).unwrap();
    pool["byName"]["assets/prefabs/npc/autoturret/effects/reload.prefab"] = json!(RELOAD_FX);
    files[0] = pool.to_string();
    let mut list: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    let chain = ["AutoTurret", "ContainerIOEntity", "IOEntity", "DecayEntity", "BaseCombatEntity", "BaseEntity"];
    let fields = json!({"startHealth": 1000.0, "numSlots": 7});
    list.push(json!({"prefabID": TURRET, "path": "assets/test/turret.prefab", "type": chain[0], "typeChain": chain, "fields": fields, "flags": 0}));
    files[1] = Value::Array(list).to_string();
    Content { truth: crate::truth::parse(&files).unwrap(), ..Default::default() }
}

#[test]
fn guns_put_in_turrets_in_one_frame_load_in_that_order() {
    let mut g = gunner_with(content());
    let at = g.pos;
    let w = g.h.sim.world_mut();
    let turrets: Vec<_> = (0..8)
        .map(|i| {
            let pos = Vec3::new(at.x + 2.0 + i as f32, at.y, at.z);
            let e = crate::entity::spawn::create_prefab(w, TURRET, pos, Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0)).unwrap();
            crate::lifecycle::server_init(w, e);
            e
        })
        .collect();
    for &e in &turrets {
        for (slot, (itemid, n)) in [(AK, 1), (RIFLE_AMMO, 60)].into_iter().enumerate() {
            let mut item = create(w, itemid, n).unwrap();
            item.position = slot as i32;
            w.get_mut::<LootInventory>(e).unwrap().0.items.push(item);
        }
    }
    let ids: Vec<u64> = turrets.iter().map(|&e| w.get::<Networkable>(e).unwrap().id.0).collect();
    let out = g.wait(1.0);
    let loaded: Vec<u64> = packets(&out, 1)
        .into_iter()
        .filter_map(|p| if let Packet::Effect(e) = p { (e.0.pooledstringid == RELOAD_FX).then_some(e.0.entity.0) } else { None })
        .collect();
    assert_eq!(loaded, ids);
}
