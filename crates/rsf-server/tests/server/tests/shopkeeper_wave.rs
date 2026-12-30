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
    let mut comps: Value = serde_json::from_str(&files[2]).unwrap();
    comps["prefabs"].as_array_mut().unwrap().push(json!({"prefabID": KEEPER, "path": "assets/test/keeper.prefab", "components": [], "syncPosition": true, "positionTickRate": 0.1}));
    files[2] = comps.to_string();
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

    /// The keeper's `EntityPosition`s the player gets over the next 1.5 s.
    fn positions(&mut self) -> Vec<rsf_net::EntityPosition> {
        let id = self.h.sim.world().get::<crate::entity::Networkable>(self.keeper).unwrap().id.0;
        let mut out = Vec::new();
        for _ in 0..75 {
            let sent = self.h.advance(std::time::Duration::from_millis(20));
            out.extend(packets(&sent, 1).into_iter().filter_map(|p| match p {
                rsf_net::Packet::EntityPosition(m) if m.id == id => Some(*m),
                _ => None,
            }));
        }
        out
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

/// A replay: the first delay (5 s or more) and the period (3 s or more) are drawn in a call the recording doesn't name.
#[test]
fn a_replayed_keeper_looks_when_the_recordings_did() {
    let mut s = Shop::new(4.0);
    s.walk(4.0, 0.0);
    let id = s.h.sim.world().get::<crate::entity::Networkable>(s.keeper).unwrap().id.0;
    let w = s.h.sim.world_mut();
    let mut pins = crate::gather::pins::SpawnPins::default();
    pins.greetings = serde_json::from_value(json!({"greeting_runs": {id.to_string(): [2.5, 4.3]}})).unwrap();
    w.insert_resource(pins);
    w.insert_resource(crate::populate::pinned::Delayed::default());
    crate::populate::pinned::start_clock(w);
    crate::npc::shopkeeper::server_init(w, s.keeper);
    let mut turns = Vec::new();
    let mut yaw = s.yaw();
    for step in 1..=70 {
        s.h.advance(std::time::Duration::from_millis(100));
        if (s.yaw() - yaw).abs() > 1.0 {
            yaw = s.yaw();
            turns.push(step);
        }
    }
    assert_eq!(turns.len(), 2, "to the player and back: {turns:?}");
    assert!((25..=26).contains(&turns[0]) && (43..=44).contains(&turns[1]), "{turns:?}");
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

/// `BaseEntity.NetworkPositionTick`: the tick that finds `hasChanged`, then six more.
#[test]
fn a_turn_sends_the_keepers_position_seven_times() {
    let mut s = Shop::new(4.0);
    s.positions();
    s.walk(4.0, 0.0);
    greeting(s.h.sim.world_mut(), s.keeper);
    let sent = s.positions();
    assert_eq!(sent.len(), 7);
    let yaw = s.yaw();
    assert!(sent.iter().all(|m| (m.rotation.y - yaw).abs() < 1e-4 && m.parent.is_none()), "{sent:?}");
    let signs = |v: &rsf_net::Vector3| (v.x.to_bits(), v.z.to_bits());
    assert!(sent.iter().all(|m| signs(&m.rotation) == (0x8000_0000, 0)), "Euler(viewAngles)'s zeros, as in vanilla's recordings: {sent:?}");
    assert!(sent.windows(2).all(|w| (0.08..0.13).contains(&(w[1].time - w[0].time))), "{sent:?}");
}

/// `ServerRotation`'s setter compares with `Quaternion ==` first, so the same facing sets no `hasChanged`.
#[test]
fn a_look_the_same_way_sends_nothing() {
    let mut s = Shop::new(4.0);
    s.positions();
    s.greet();
    assert_eq!(s.positions().len(), 0);
    let yaw = s.yaw();
    let (w, k) = (s.h.sim.world_mut(), s.keeper);
    let aim = rsf_physics::v3((yaw + 0.05).to_radians().sin(), 0.0, (yaw + 0.05).to_radians().cos());
    crate::npc::shopkeeper::set_aim_direction(w, k, aim);
    assert_eq!((s.yaw(), s.positions().len()), (yaw, 0), "0.05 degrees off is equal to Unity");
}

/// `ServerRotation` is `localRotation`, and vanilla assigns it the eyes' world rotation.
#[test]
fn a_parented_keeper_sends_its_local_pose_and_its_parent() {
    let mut s = Shop::new(4.0);
    let w = s.h.sim.world_mut();
    let at = w.get::<Transform>(s.keeper).unwrap().position;
    let base = spawn(w, KEEPER, Vec3::new(at.x, at.y - 1.0, at.z), None);
    w.get_mut::<Transform>(base).unwrap().rotation = Vec3::new(0.0, 90.0, 0.0);
    crate::children::parenting::set_parent(w, s.keeper, Some(base), 0, true, true);
    let parent = w.get::<crate::entity::Networkable>(base).unwrap().id.0;
    s.positions();
    crate::npc::shopkeeper::set_aim_direction(s.h.sim.world_mut(), s.keeper, rsf_physics::v3(0.0, 0.0, -1.0));
    let sent = s.positions();
    assert_eq!(sent.len(), 7);
    assert!(sent.iter().all(|m| m.parent == Some(parent) && (m.rotation.y - 180.0).abs() < 0.01 && (m.position.y - 1.0).abs() < 0.01), "{sent:?}");
    assert!((s.yaw() - 270.0).abs() < 0.01, "its world facing is under the parent's: {}", s.yaw());
}

#[test]
fn a_keeper_does_not_wave_at_a_player_behind_it_or_too_far() {
    assert_eq!(Shop::new(-4.0).greet(), 0);
    assert_eq!(Shop::new(14.0).greet(), 0);
}
