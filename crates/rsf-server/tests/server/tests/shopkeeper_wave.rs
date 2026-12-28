//! `NPCShopKeeper.Greeting`: whom a keeper waves at, and where it looks.

use bevy_ecs::prelude::*;
use serde_json::{Value, json};

use super::car_lift_car::spawn;
use super::damage_fixture::{player, truth_files};
use super::harness::{Harness, packets};
use crate::entity::Transform;
use crate::math::Vec3;
use crate::npc::shopkeeper::{greeting, server_init_greeting};
use crate::sim::Content;

const KEEPER: u32 = 0x7600_0011;
const SHOP_EVENT: u32 = 0x7600_0012;
const WAVE: [u8; 4] = [4, 0, 0, 0];

fn content() -> Content {
    let mut files = truth_files();
    let mut pool: Value = serde_json::from_str(&files[0]).unwrap();
    pool["byName"]["clientnotifyshopevent"] = json!(SHOP_EVENT);
    files[0] = pool.to_string();
    let mut list: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    let chain = ["NPCShopKeeper", "NPCPlayer", "BasePlayer", "BaseCombatEntity", "BaseEntity"];
    list.push(json!({"prefabID": KEEPER, "path": "assets/test/keeper.prefab", "type": chain[0], "typeChain": chain, "fields": {"startHealth": 100.0}, "flags": 0}));
    files[1] = Value::Array(list).to_string();
    Content { truth: crate::truth::parse(&files).unwrap(), physics: Some(crate::physics::Physics::empty()), ..Default::default() }
}

struct Shop {
    h: Harness,
    me: Entity,
    keeper: Entity,
}

impl Shop {
    /// A keeper facing north, the player `ahead` metres north of it.
    fn new(ahead: f32) -> Self {
        let mut h = Harness::with_content(|_| {}, content());
        h.join(1, 7);
        let me = player(&h, 1);
        let pos = h.sim.world().get::<Transform>(me).unwrap().position;
        h.wake(1, pos);
        let w = h.sim.world_mut();
        let keeper = spawn(w, KEEPER, Vec3::new(pos.x, pos.y, pos.z - ahead), None);
        server_init_greeting(w, keeper);
        h.advance_updates();
        Self { h, me, keeper }
    }

    /// The waves the player gets from one `Greeting`.
    fn greet(&mut self) -> usize {
        greeting(self.h.sim.world_mut(), self.keeper);
        packets(&self.h.advance_updates(), 1)
            .iter()
            .filter(|p| matches!(p, rsf_net::Packet::RpcMessage(r) if r.name_id == SHOP_EVENT && r.args == WAVE))
            .count()
    }

    fn walk(&mut self, dx: f32, dz: f32) {
        let mut t = self.h.sim.world_mut().get_mut::<Transform>(self.me).unwrap();
        t.position.x += dx;
        t.position.z += dz;
    }

    fn yaw(&self) -> f32 {
        self.h.sim.world().get::<Transform>(self.keeper).unwrap().rotation.y
    }
}

#[test]
fn a_keeper_waves_once_at_a_player_and_again_after_the_player_was_away() {
    let mut s = Shop::new(4.0);
    assert_eq!([s.greet(), s.greet()], [1, 0]);
    s.walk(0.0, 40.0);
    assert_eq!(s.greet(), 0, "nobody near: the keeper does not even look");
    s.walk(0.0, -40.0);
    assert_eq!(s.greet(), 0, "it still remembers the last player it waved at");
}

/// ServerInit's `InvokeRandomized(Greeting, 5..10, 5, 0..2)` on a running server.
#[test]
fn a_keeper_waves_on_its_own_within_ten_seconds() {
    let mut s = Shop::new(4.0);
    let waved = (0..11).any(|_| {
        let out = s.h.advance(std::time::Duration::from_secs(1));
        packets(&out, 1).iter().any(|p| matches!(p, rsf_net::Packet::RpcMessage(r) if r.name_id == SHOP_EVENT && r.args == WAVE))
    });
    assert!(waved);
}

#[test]
fn a_keeper_turns_to_the_player_it_waves_at_and_back_at_its_next_look() {
    let mut s = Shop::new(4.0);
    s.walk(4.0, 0.0);
    assert_eq!(s.greet(), 1);
    assert!((s.yaw() - 45.0).abs() < 0.01, "{}", s.yaw());
    s.greet();
    assert!(s.yaw().abs() < 0.01, "{}", s.yaw());
}

#[test]
fn a_keeper_does_not_wave_at_a_player_behind_it_or_too_far() {
    assert_eq!(Shop::new(-4.0).greet(), 0);
    assert_eq!(Shop::new(14.0).greet(), 0);
}
