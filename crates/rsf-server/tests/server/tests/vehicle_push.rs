//! `RPC_WantsPush` on the harness: a stationary RHIB costs the pusher 3 calories; a moving one
//! (`MotorRowboat.CanPushNow`), one pushed under 1 s ago and a sofa (no `rigidBody`) cost nothing.

use rsf_net::{Packet, Payload, RpcMessage};
use serde_json::{Value, json};

use super::damage_fixture::{player, truth_files};
use super::harness::{Harness, packets};
use crate::base::flags::{self, RESERVED7, RESERVED9};
use crate::entity::player::{Player, model_flags};
use crate::entity::{Networkable, Transform};
use crate::math::Vec3;
use crate::metabolism::Metabolism;
use crate::net::NetCommand;
use crate::sim::Content;

const RHIB: u32 = 0x7300_0001;
const SOFA: u32 = 0x7300_0002;
const WANTS_PUSH: u32 = 0x7300_0003;
const PUSH_LAND: u32 = 0x7300_0004;
const PUSH_WATER: u32 = 0x7300_0005;

fn record(id: u32, path: &str, chain: &[&str], rigid_body: Value) -> Value {
    json!({
        "prefabID": id, "path": path, "type": chain[0], "typeChain": chain,
        "fields": { "rigidBody": rigid_body, "startHealth": 300.0 }, "flags": 0
    })
}

fn content() -> Content {
    let mut files = truth_files();
    let mut pool: Value = serde_json::from_str(&files[0]).unwrap();
    pool["byName"]["rpc_wantspush"] = json!(WANTS_PUSH);
    pool["byName"]["assets/test/push-land.prefab"] = json!(PUSH_LAND);
    pool["byName"]["assets/test/push-water.prefab"] = json!(PUSH_WATER);
    files[0] = pool.to_string();
    let mut list: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    let boat = ["RHIB", "MotorRowboat", "BaseBoat", "BaseVehicle", "BaseMountable", "BaseCombatEntity", "BaseEntity"];
    let sofa = ["BaseVehicle", "BaseMountable", "BaseCombatEntity", "BaseEntity"];
    let mut rhib = record(RHIB, "assets/test/rhib.prefab", &boat, json!("Rigidbody:rhib"));
    rhib["fields"]["pushLandEffect"] = json!("assets/test/push-land.prefab");
    rhib["fields"]["pushWaterEffect"] = json!("assets/test/push-water.prefab");
    list.push(rhib);
    list.push(record(SOFA, "assets/test/sofa.prefab", &sofa, Value::Null));
    files[1] = Value::Array(list).to_string();
    Content { truth: crate::truth::parse(&files).unwrap(), ..Default::default() }
}

struct Push {
    h: Harness,
    target: u64,
}

impl Push {
    /// An on-ground player 2 m from a fresh `prefab`.
    fn new(prefab: u32) -> Self {
        let mut h = Harness::with_content(|_| {}, content());
        h.join(1, 7);
        let p = player(&h, 1);
        let pos = h.sim.world().get::<Transform>(p).unwrap().position;
        h.wake(1, pos);
        let w = h.sim.world_mut();
        w.get_mut::<Player>(p).unwrap().model_state.flags |= model_flags::ON_GROUND;
        let at = Vec3::new(pos.x, pos.y, pos.z + 2.0);
        let e = crate::entity::spawn::create_prefab(w, prefab, at, Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0)).unwrap();
        crate::lifecycle::server_init(w, e);
        let target = w.get::<Networkable>(e).unwrap().id.0;
        Self { h, target }
    }

    fn set_stationary(&mut self, on: bool) {
        let w = self.h.sim.world_mut();
        let e = w.resource::<crate::entity::NetIndex>().0[&crate::entity::NetId(self.target)];
        flags::set(w, e, RESERVED7, on);
    }

    fn calories(&self) -> f32 {
        self.h.sim.world().get::<Metabolism>(player(&self.h, 1)).unwrap().calories.value
    }

    fn send(&mut self) -> Vec<NetCommand> {
        let msg = RpcMessage { entity: self.target, name_id: WANTS_PUSH, args: vec![] };
        self.h.send(1, msg.encode().unwrap())
    }

    /// The calories one push costs.
    fn push(&mut self) -> f32 {
        let before = self.calories();
        self.send();
        before - self.calories()
    }

    /// The effects one push sends the pusher: pooled string, entity.
    fn push_effects(&mut self) -> Vec<(u32, u64)> {
        let out = self.send();
        let fx = |p| if let Packet::Effect(e) = p { Some((e.0.pooledstringid, e.0.entity.0)) } else { None };
        packets(&out, 1).into_iter().filter_map(fx).collect()
    }
}

#[test]
fn a_boat_push_sounds_on_land_or_water() {
    for (submerged, fx) in [(false, PUSH_LAND), (true, PUSH_WATER)] {
        let mut p = Push::new(RHIB);
        p.set_stationary(true);
        let w = p.h.sim.world_mut();
        let e = w.resource::<crate::entity::NetIndex>().0[&crate::entity::NetId(p.target)];
        flags::set(w, e, RESERVED9, submerged);
        assert_eq!(p.push_effects(), [(fx, p.target)], "submerged {submerged}");
        assert_eq!(p.push_effects(), [], "RecentlyPushed");
    }
}

#[test]
fn a_stationary_rhib_push_costs_3_calories_once_a_second() {
    let mut p = Push::new(RHIB);
    p.set_stationary(true);
    assert_eq!(p.push(), 3.0);
    assert_eq!(p.push(), 0.0, "RecentlyPushed");
}

#[test]
fn a_moving_rhib_refuses_the_push() {
    let mut p = Push::new(RHIB);
    p.set_stationary(false);
    assert_eq!(p.push(), 0.0);
}

#[test]
fn a_sofa_has_no_rigidbody_to_push() {
    let mut p = Push::new(SOFA);
    assert_eq!(p.push(), 0.0);
}
