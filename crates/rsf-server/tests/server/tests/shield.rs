//! The worn wooden shield with 26139947's values (entities.json, protection.json): the block A asks
//! for, its power, and the hits it takes. Expected numbers follow `Shield.ShieldBlockTick` and
//! `Shield.ServerSideAttack`.

use std::time::Duration;

use bevy_ecs::entity::Entity;
use rsf_net::{NetReader, Packet};
use serde_json::{Value, json};

use super::damage_fixture::{A_ROCK, Fight, player, truth_files};
use super::harness::*;
use super::metabolism_fixture::rpc;
use crate::base::flags::{BROKEN, RESERVED4, RESERVED6};
use crate::combat::hit::HitInfo;
use crate::combat::shield_port::{Attacker, process_angle_based_shield_detection};
use crate::entity::held::Held;
use crate::entity::invoke::Invoke;
use crate::entity::invoke_lockstep::pending;
use crate::entity::inventory::PlayerInventory;
use crate::entity::player::{Player, life};
use crate::entity::world_item::WorldItem;
use crate::entity::{NetId, NetIndex, Networkable, Transform};
use crate::item::moves::WEAR;
use crate::math::Vec3;
use crate::net::NetCommand;
use crate::sim::Content;

const SHIELD: i32 = 1_604_837_581;
const SHIELD_PATH: &str = "assets/prefabs/weapons/wooden shield/woodenshield.entity.prefab";
const TOGGLE: u32 = 2_238_556_937;
const POWER: u32 = 0x7200_0001;
const HIT: u32 = 0x7200_0002;
/// `Rust.DamageType.Bite`.
const BITE: usize = 14;

const MAX_BLOCK: f32 = 6.0;
const MIN_BLOCK: f32 = 1.0;
const LOSE_ONE_SECOND: f32 = 25.0;
const FRAME: Duration = Duration::from_millis(50);

fn content() -> Content {
    let mut files = truth_files();
    let mut pool: Value = serde_json::from_str(&files[0]).unwrap();
    pool["byName"]["clientupdateshieldpowertime"] = json!(POWER);
    pool["byName"]["clientshieldhit"] = json!(HIT);
    files[0] = pool.to_string();
    let mut e: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    for r in e.iter_mut().filter(|r| r["type"] == "BaseMelee") {
        r["fields"]["canBeUsedWithShield"] = json!(true);
    }
    e.push(json!({"prefabID": 3_637_711_865u32, "path": SHIELD_PATH, "type": "Shield",
        "typeChain": ["Shield", "HeldEntity", "BaseEntity"],
        "fields": {"handBone": "l_prop", "DamageMitigationFactor": 0.8, "MaxBlockTime": MAX_BLOCK, "MinBlockTime": MIN_BLOCK,
            "damageToLoseOneSecond": LOSE_ONE_SECOND, "chargeDelay": 1.0, "ShieldOnBackToggleCooldown": 3.0,
            "Protection": "ProtectionProperties:ShieldWooden",
            "holsterInfo": {"slot": "BACK_SHIELD", "displayWhenHolstered": true, "holsterBone": "spine3"}}}));
    files[1] = Value::Array(e).to_string();
    let mut items: Vec<Value> = serde_json::from_str(&files[3]).unwrap();
    items.push(json!({"itemid": SHIELD, "shortname": "wooden.shield", "stackable": 1, "flags": "Backpack", "itemType": "Generic",
        "category": "Attire", "condition": {"enabled": true, "max": 300.0},
        "components": [{"$type": "ItemModEntity", "entityPrefab": SHIELD_PATH, "playerOnlyEntity": false},
            {"$type": "ItemModShield"}, {"$type": "ItemModWearable"}]}));
    files[3] = Value::Array(items).to_string();
    let mut prot: Vec<Value> = serde_json::from_str(&files[4]).unwrap();
    prot.push(json!({"name": "ShieldWooden", "density": 3.0, "amounts": {"Bite": 0.4, "Blunt": 0.35}}));
    files[4] = Value::Array(prot).to_string();
    Content { truth: crate::truth::parse(&files).unwrap(), ..Default::default() }
}

struct Worn {
    f: Fight,
    item: u64,
    id: u64,
    e: Entity,
}

impl Worn {
    /// A wears the shield, in hand beside its rock.
    fn new() -> Self {
        let mut f = Fight::with(content());
        let a = player(&f.h, 1);
        let w = f.h.sim.world_mut();
        let it = crate::gather::give::create(w, SHIELD, 1).unwrap();
        let (item, id) = (it.uid, it.held_entity);
        crate::gather::give::place(w, a, it, |c, d, i| c.give(d, i, Some(WEAR))).unwrap();
        let e = w.resource::<NetIndex>().0[&NetId(id)];
        f.a_item = A_ROCK;
        f.wait(0.2);
        let worn = Self { f, item, id, e };
        assert!(worn.has(RESERVED4), "in hand");
        worn
    }

    fn has(&self, flag: i32) -> bool {
        self.f.h.sim.world().get::<Held>(self.e).unwrap().flags & flag != 0
    }

    fn toggle(&mut self, conn: u64, on: bool) -> Vec<NetCommand> {
        self.f.h.send(conn, rpc(self.id, TOGGLE, vec![u8::from(on)]))
    }

    /// Frames of 50 ms until `done`; the seconds they took and the powers A was sent.
    fn until(&mut self, limit: u32, done: impl Fn(&Self) -> bool) -> (f32, Vec<f32>) {
        let mut sent = Vec::new();
        for n in 0..=limit {
            if done(self) {
                return (n as f32 * FRAME.as_secs_f32(), sent);
            }
            let out = self.f.wait(FRAME.as_secs_f32());
            sent.extend(powers(&out));
        }
        panic!("not within {limit} frames");
    }

    fn health(&self) -> f32 {
        self.f.h.sim.world().get::<Player>(player(&self.f.h, 1)).unwrap().health
    }

    fn condition(&self) -> f32 {
        let inv = self.f.h.sim.world().get::<PlayerInventory>(player(&self.f.h, 1)).unwrap();
        inv.containers.item(self.item).unwrap().condition.unwrap().0
    }

    /// B bites A for `amount` from 2 m before or behind it.
    fn bite(&mut self, amount: f32, front: bool) -> (bool, Vec<NetCommand>) {
        let (a, entity, p) = (player(&self.f.h, 1), player(&self.f.h, 2), self.f.a_pos);
        let f = crate::combat::player::body_forward(self.f.h.sim.world(), a);
        let by = if front { 2.0 } else { -2.0 };
        // facing away or not, its transform.forward moves the point by 1 m only
        let from = Attacker { entity, position: [p.x + f.x * by, p.y, p.z + f.z * by], rotation: [0.0, 0.0, 0.0, 1.0] };
        let hit = process_angle_based_shield_detection(self.f.h.sim.world_mut(), a, amount, BITE, from);
        (hit, self.f.h.advance(Duration::ZERO))
    }
}

fn args(out: &[NetCommand], conn: u64, name: u32) -> Vec<Vec<u8>> {
    let rpcs = packets(out, conn).into_iter().filter_map(|p| match p {
        Packet::RpcMessage(r) if r.name_id == name => Some(r.args),
        _ => None,
    });
    rpcs.collect()
}

fn powers(out: &[NetCommand]) -> Vec<f32> {
    args(out, 1, POWER).iter().map(|a| NetReader::new(a).f32().unwrap()).collect()
}

fn near(a: f32, b: f32, by: f32) {
    assert!((a - b).abs() <= by, "{a} is not {b} ± {by}");
}

#[test]
fn only_the_owner_toggles_and_a_block_lasts_the_minimum() {
    let mut s = Worn::new();
    s.toggle(2, true);
    s.f.wait(0.05);
    assert!(!s.has(RESERVED6), "FromOwner");
    s.toggle(1, true);
    s.until(2, |s| s.has(RESERVED6));
    s.toggle(1, false);
    let (secs, _) = s.until(40, |s| !s.has(RESERVED6));
    near(secs, MIN_BLOCK, 0.11);
}

#[test]
fn the_power_fills_while_blocking_and_drains_after_the_charge_delay() {
    let mut s = Worn::new();
    s.toggle(1, true);
    s.until(2, |s| s.has(RESERVED6));
    let (secs, sent) = s.until(140, |s| !s.has(RESERVED6));
    near(secs, MAX_BLOCK, 0.11);
    assert!(sent.windows(2).all(|w| w[0] < w[1]), "{sent:?}");
    // One send each time more than 0.5 s passed: 11 frames of 50 ms (10 when the clock's rounding is above).
    assert!(sent.windows(2).all(|w| (0.499..=0.551).contains(&((w[1] - w[0]) * MAX_BLOCK))), "{sent:?}");

    // Still wanted: raised again once the power is under MaxBlockTime - MinBlockTime, 1 s of delay and 1 s of drain later.
    let (secs, _) = s.until(60, |s| s.has(RESERVED6));
    near(secs, 1.0 + MIN_BLOCK, 0.11);

    s.toggle(1, false);
    s.until(40, |s| !s.has(RESERVED6));
    let (secs, sent) = s.until(200, |s| !pending(s.f.h.sim.world(), s.e, Invoke::ShieldBlockTick));
    // 5 s when it was raised, 6 s (its limit, or 1 s of minimum block) when lowered.
    near(secs, 1.0 + MAX_BLOCK, 0.16);
    assert!(sent.windows(2).all(|w| w[0] >= w[1]), "{sent:?}");
}

#[test]
fn a_blocked_bite_costs_power_condition_and_a_fifth_of_the_scaled_damage() {
    let mut s = Worn::new();
    s.toggle(1, true);
    s.until(2, |s| s.has(RESERVED6));
    let (health, condition) = (s.health(), s.condition());
    let (hit, first) = s.bite(10.0, true);
    assert!(hit);
    // 10 × (1 - 0.4) = 6: 1.2 to A, 4.8 to the item.
    near(health - s.health(), 1.2, 1e-3);
    near(condition - s.condition(), 4.8, 1e-3);
    assert_eq!(args(&first, 2, HIT).len(), 1, "the group sees the hit");
    assert_eq!(args(&first, 1, HIT)[0][0], 0, "no melee weapon");
    let (_, second) = s.bite(10.0, true);
    let (p, q) = (powers(&first)[0], powers(&second)[0]);
    near((q - p) * MAX_BLOCK, 10.0 / LOSE_ONE_SECOND, 0.051);
    let (_, third) = s.bite(200.0, true);
    assert_eq!(powers(&third)[0], 1.0, "at most MaxBlockTime");
    s.f.wait(0.05);
    assert!(!s.has(RESERVED6), "spent");
}

#[test]
fn no_block_and_a_bite_from_behind_leave_the_hit_to_the_caller() {
    let mut s = Worn::new();
    let (health, condition) = (s.health(), s.condition());
    assert!(!s.bite(10.0, true).0, "not blocking");
    s.toggle(1, true);
    s.until(2, |s| s.has(RESERVED6));
    let (hit, out) = s.bite(10.0, false);
    assert!(!hit, "from behind");
    assert!(args(&out, 1, HIT).is_empty());
    near(s.health(), health, 1e-2);
    assert_eq!(s.condition(), condition);
}

/// A client's zero shield pose, clamped by `ServerTick`; `SetOwnerPlayer` starts at `Identity()` again.
#[test]
fn the_tick_holds_the_pose_and_a_new_owner_resets_it() {
    let mut s = Worn::new();
    s.f.wait(0.2);
    let a = player(&s.f.h, 1);
    let w = s.f.h.sim.world_mut();
    let t = *w.get::<Transform>(s.e).unwrap();
    assert_eq!(t.position, Vec3::new(0.0, 0.66, 0.0));
    near(t.rotation.x, 2.5, 1e-5);
    crate::entity::held::set_owner_player(w, NetId(s.id), a);
    let t = w.get::<Transform>(s.e).unwrap();
    assert_eq!((t.position, t.rotation), (Vec3::ZERO, Vec3::ZERO));
}

/// A hit on the shield's own collider: mitigated without a block too, but no power is spent.
#[test]
fn a_hit_on_the_lowered_shield_is_mitigated_without_power() {
    let mut s = Worn::new();
    let (health, condition) = (s.health(), s.condition());
    let (b, at) = (player(&s.f.h, 2), rsf_physics::v3(s.f.a_pos.x, s.f.a_pos.y, s.f.a_pos.z));
    let mut info = HitInfo::new_damage(Some(b), s.e, BITE, 10.0, at, at);
    crate::entity::shield::on_attacked(s.f.h.sim.world_mut(), s.e, &mut info);
    let out = s.f.h.advance(Duration::ZERO);
    near(health - s.health(), 1.2, 1e-3);
    near(condition - s.condition(), 4.8, 1e-3);
    assert!(powers(&out).is_empty());
    assert_eq!(args(&out, 1, HIT).len(), 1);
}

impl Worn {
    /// The dropped items' (net id, uid, position), in net id order.
    fn dropped(&mut self) -> Vec<(u64, u64, Vec3)> {
        let w = self.f.h.sim.world_mut();
        let mut q = w.query::<(&Networkable, &WorldItem, &Transform)>();
        let mut v: Vec<_> = q.iter(w).map(|(n, i, t)| (n.id.0, i.0.uid, t.position)).collect();
        v.sort_by_key(|d| d.0);
        v
    }

    fn worn(&self) -> bool {
        let inv = self.f.h.sim.world().get::<PlayerInventory>(player(&self.f.h, 1)).unwrap();
        inv.containers.0[WEAR].find(self.item).is_some()
    }
}

/// `PlayerBelt.DropActive`: the shield first, the active item after it, from the same point.
#[test]
fn a_death_drops_the_shield_before_the_held_item() {
    let mut s = Worn::new();
    let a = player(&s.f.h, 1);
    crate::combat::wounded::die(s.f.h.sim.world_mut(), a, None);
    let d = s.dropped();
    assert_eq!(d.iter().map(|d| d.1).collect::<Vec<_>>(), [s.item, A_ROCK]);
    assert_eq!(d[0].2, d[1].2);
    assert!(!s.worn());
}

/// `BasePlayer.Die` drops before `WoundInsteadOfDying`.
#[test]
fn a_wounded_player_loses_the_shield_too() {
    let mut s = Worn::new();
    let a = player(&s.f.h, 1);
    let at = rsf_physics::Vec3::from(s.f.a_pos);
    let mut info = HitInfo::new_damage(None, a, BITE, 16.0, at, at);
    info.use_protection = false;
    let w = s.f.h.sim.world_mut();
    w.get_mut::<Player>(a).unwrap().health = 5.0;
    crate::combat::player::on_attacked(w, a, &mut info);
    let p = w.get::<Player>(a).unwrap();
    assert!(p.has(crate::combat::wounded::WOUNDED) && p.lifestate != life::DEAD);
    assert_eq!(s.dropped().iter().map(|d| d.1).collect::<Vec<_>>(), [s.item, A_ROCK]);
    assert!(!s.worn());
}

/// `GetActiveShield` needs a held item that takes a shield.
#[test]
fn a_death_with_nothing_held_drops_no_shield() {
    let mut s = Worn::new();
    let a = player(&s.f.h, 1);
    s.f.h.sim.world_mut().get_mut::<PlayerInventory>(a).unwrap().active_item = 0;
    let at = rsf_physics::Vec3::from(s.f.a_pos);
    crate::combat::death::drop_active(s.f.h.sim.world_mut(), a, at, rsf_physics::Vec3::ZERO);
    assert!(s.dropped().is_empty());
    assert!(s.worn());
}

/// `Shield.DestroyShield`, with something held or not.
#[test]
fn a_broken_shield_lets_go_of_what_sticks_in_it() {
    for held in [true, false] {
        let mut s = Worn::new();
        let (a, e) = (player(&s.f.h, 1), s.e);
        let at = Vec3::new(s.f.a_pos.x, s.f.a_pos.y + 1.0, s.f.a_pos.z);
        let w = s.f.h.sim.world_mut();
        let stuck = [0.0, 0.5].map(|dx| {
            let it = crate::gather::give::create(w, SHIELD, 1).unwrap();
            let c = crate::entity::world_item::drop(w, it, Vec3::new(at.x + dx, at.y, at.z)).unwrap();
            crate::children::parenting::set_parent(w, c, Some(e), 0, true, false);
            c
        });
        assert!(stuck.iter().all(|&c| crate::children::parent_of(w, c) == Some(e)));
        let before = stuck.map(|c| w.get::<Transform>(c).unwrap().position);
        if !held {
            w.get_mut::<PlayerInventory>(a).unwrap().active_item = 0;
        }
        crate::entity::shield::on_flags_changed(w, e, 0, BROKEN);
        assert!(stuck.iter().all(|&c| crate::children::parent_of(w, c).is_none()), "held: {held}");
        assert_eq!(stuck.map(|c| w.get::<Transform>(c).unwrap().position), before);
    }
}
