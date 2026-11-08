//! `VineMountable` without launch points (`vehicle::vine`): `SV_Descend` mounts and turns the vine
//! `On`; from then on every rider is put off the next frame.

use std::time::Duration;

use bevy_ecs::entity::Entity;
use rsf_net::{Payload, RpcMessage};
use serde_json::json;

use super::ballista_fixture::content;
use super::damage_fixture::player;
use super::harness::Harness;
use crate::base::flags::{self, ON, RESERVED2};
use crate::entity::{Networkable, Transform};
use crate::math::Vec3;
use crate::vehicle::vine::{SV_DESCEND, SV_SWING};

const VINE: u32 = 3_723_401_517;
const PATH: &str = "assets/prefabs/misc/jungle/vineswing/vineswingmountable.prefab";

struct Vine {
    h: Harness,
    vine: Entity,
    id: u64,
}

impl Vine {
    fn new() -> Self {
        let c = content(|d| {
            let e = &mut d["entities"][0];
            e["prefabID"] = json!(VINE);
            e["path"] = json!(PATH);
            e["type"] = json!("VineMountable");
            e["typeChain"] = json!(["VineMountable", "BaseMountable", "BaseCombatEntity", "BaseEntity"]);
            let c = &mut d["components"][0];
            c["prefabID"] = json!(VINE);
            c["path"] = json!(PATH);
            c["components"].as_array_mut().unwrap().retain(|x| x["$type"] == "MountPoints");
        });
        let mut h = Harness::with_content(|_| {}, c);
        h.join(1, 7);
        let pos = h.sim.world().get::<Transform>(player(&h, 1)).unwrap().position;
        h.wake(1, pos);
        let w = h.sim.world_mut();
        let at = Vec3::new(pos.x, pos.y, pos.z + 1.0);
        let vine = crate::entity::spawn::create_prefab(w, VINE, at, Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0)).unwrap();
        crate::lifecycle::server_init(w, vine);
        let id = w.get::<Networkable>(vine).unwrap().id.0;
        h.advance(Duration::from_millis(100));
        Self { h, vine, id }
    }

    fn rpc(&mut self, name_id: u32, args: Vec<u8>) {
        let msg = RpcMessage { entity: self.id, name_id, args };
        self.h.send(1, msg.encode().unwrap());
    }

    fn mounted(&self) -> bool {
        self.h.sim.world().get::<crate::vehicle::Mounted>(player(&self.h, 1)).is_some()
    }

    fn frame(&mut self) {
        self.h.advance(Duration::from_millis(15));
    }
}

#[test]
fn descended_vine_puts_every_rider_off() {
    let mut v = Vine::new();
    v.rpc(SV_DESCEND, vec![]);
    let w = v.h.sim.world();
    assert!(flags::has(w, v.vine, ON) && flags::has(w, v.vine, RESERVED2));
    assert!(v.mounted(), "the invoke runs after the mount's frame");
    v.frame();
    v.frame();
    assert!(!v.mounted(), "ProcessMovement finds no launch points: DismountAllPlayers");
    assert!(flags::has(v.h.sim.world(), v.vine, ON), "On never clears");

    v.rpc(SV_DESCEND, vec![]);
    assert!(v.mounted());
    v.frame();
    v.frame();
    assert!(!v.mounted(), "every later rider is put off the next frame");
}

#[test]
fn swing_without_destinations_does_nothing() {
    let mut v = Vine::new();
    v.rpc(SV_SWING, vec![1]);
    v.frame();
    assert!(!v.mounted());
    assert_eq!(flags::get(v.h.sim.world(), v.vine) & ON, 0);
}
