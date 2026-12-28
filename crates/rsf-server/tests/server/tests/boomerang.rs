//! The boomerang thrown through `BaseMelee.CLEntityThrow`: caught again, broken off on a player, put away.

use bevy_ecs::prelude::Entity;
use rsf_net::Packet;
use serde_json::{Value, json};

use super::damage_fixture::{Fight, player, truth_files};
use super::harness::*;
use super::weapons_fixture::{combat, give_a, hold, patch_truth, rpc};
use crate::combat::data::CombatData;
use crate::entity::inventory::PlayerInventory;
use crate::entity::world_item::WorldItem;
use crate::entity::{Networkable, Transform};
use crate::net::NetCommand;
use crate::sim::Content;

const BOOMERANG: i32 = 9011;
const HELD: u32 = 2_009_011;
const THROWN: u32 = 2_009_012;
const CAUGHT: u32 = 7_000_101;
const SET_CLIENT_PLAYER: u32 = 7_000_102;
const FRAME: f32 = 0.05;

struct Throw {
    f: Fight,
    uid: u64,
    held: u64,
}

fn ready() -> Throw {
    let mut files = truth_files();
    patch_truth(&mut files);
    let mut entities: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    let (held, thrown) = ("assets/test/boomerang.entity.prefab", "assets/test/boomerang.thrown.entity.prefab");
    entities.push(json!({"prefabID": HELD, "path": held, "type": "Boomerang",
        "typeChain": ["Boomerang", "BaseMelee", "AttackEntity", "HeldEntity", "BaseEntity"],
        "fields": {"handBone": "r_prop", "canThrowAsEntity": true, "ThrowFullStack": true, "deployDelay": 1.0}}));
    entities.push(json!({"prefabID": THROWN, "path": thrown, "type": "ThrownBoomerang", "typeChain": ["ThrownBoomerang", "BaseEntity"],
        "fields": {"boomerangItem": "item:boomerang", "lerpSpeed": 20.0, "secondsUntilStartArc": 0.5, "timeToReturnOnArc": 0.5}}));
    files[1] = Value::Array(entities).to_string();
    let mut items: Vec<Value> = serde_json::from_str(&files[3]).unwrap();
    items.push(json!({"itemid": BOOMERANG, "shortname": "boomerang", "stackable": 1, "flags": "0", "itemType": "Generic",
        "category": "Weapon", "condition": {"enabled": true, "max": 100.0},
        "components": [{"$type": "ItemModEntity", "entityPrefab": held, "playerOnlyEntity": false},
            {"$type": "ItemModEntityThrow", "entityPrefab": thrown, "consumeOnThrow": false, "throwVelocity": 5.0}]}));
    files[3] = Value::Array(items).to_string();
    let mut truth = crate::truth::parse(&files).unwrap();
    truth.pool.insert("RPC_Caught", CAUGHT);
    truth.pool.insert("SetClientPlayer", SET_CLIENT_PLAYER);
    let mut f = Fight::with_combat(Content { truth, ..Default::default() }, &combat());
    let bodies = json!({"prefabs": [{"prefabID": THROWN, "layer": 0, "colliders": [], "serverProjectileType": "ThrownBoomerangServerProjectile",
        "serverProjectile": {"speed": 40.0, "radius": 0.3, "worldAttackRadius": 0.15, "gravityModifier": 0.0, "scanRange": 0.0,
            "damageTypes": [{"type": 11, "amount": 45.0}]}}]});
    let bodies = crate::weapons::data::parse(&bodies.to_string()).unwrap();
    f.h.sim.world_mut().resource_mut::<CombatData>().explosives.extend(bodies);
    let (uid, held) = give_a(&mut f, BOOMERANG, 1, true);
    hold(&mut f, uid, 1.5);
    Throw { f, uid, held }
}

impl Throw {
    fn send(&mut self, direction: [f32; 3]) -> Vec<NetCommand> {
        let at = self.f.a_pos;
        let args = [at.x, at.y + 1.5, at.z].into_iter().chain(direction).flat_map(f32::to_le_bytes).collect();
        let decls = crate::rpc_surface::by_id();
        let id = *decls.iter().find(|(_, d)| d.iter().any(|d| d.key == "BaseMelee.CLEntityThrow")).unwrap().0;
        rpc(&mut self.f, self.held, id, args)
    }

    fn flying(&mut self) -> Option<Entity> {
        let w = self.f.h.sim.world_mut();
        w.query::<(Entity, &Networkable)>().iter(w).find(|(_, n)| n.prefab_id == THROWN).map(|(e, _)| e)
    }

    fn has_item(&self) -> bool {
        let w = self.f.h.sim.world();
        w.get::<PlayerInventory>(player(&self.f.h, 1)).unwrap().containers.item(self.uid).is_some()
    }

    fn dropped(&mut self) -> Vec<(f32, bool)> {
        let w = self.f.h.sim.world_mut();
        let parented = |w: &bevy_ecs::world::World, e| crate::entity::bounds::parent_entity(w, e).is_some();
        let found: Vec<_> = w.query::<(Entity, &WorldItem)>().iter(w).map(|(e, i)| (e, i.0.clone())).collect();
        found.into_iter().filter(|(_, i)| i.itemid == BOOMERANG).map(|(e, i)| (i.condition.unwrap().0, parented(w, e))).collect()
    }
}

/// `RPC_Caught`'s and `SetClientPlayer`'s arguments, as A heard them.
fn heard(out: &[NetCommand]) -> Vec<(u32, Vec<u8>)> {
    let ours = |p| match p {
        Packet::RpcMessage(r) if [CAUGHT, SET_CLIENT_PLAYER].contains(&r.name_id) => Some((r.name_id, r.args)),
        _ => None,
    };
    packets(out, 1).into_iter().filter_map(ours).collect()
}

#[test]
fn a_thrown_boomerang_flies_out_and_is_caught() {
    let mut t = ready();
    // north: its arc comes back on the west side, clear of B
    assert_eq!(heard(&t.send([0.0, 0.0, 1.0])), [(CAUGHT, vec![1])]);
    let e = t.flying().expect("in the air");
    assert!(heard(&t.send([0.0, 0.0, 1.0])).is_empty(), "nothing in hand to throw");

    let mut out = Vec::new();
    let mut far = 0f32;
    // the last frame before the arc's end sets the line it flies on: at 20 fps that misses the hand
    for _ in 0..200 {
        out.extend(t.f.wait(1.0 / 60.0));
        let Some(at) = t.f.h.sim.world().get::<Transform>(e).map(|t| t.position) else { break };
        far = far.max((at.z - t.f.a_pos.z).abs());
    }
    assert!((17.5..=22.5).contains(&far), "40 m/s for 0.5 s: {far}");
    assert_eq!(heard(&out), [(SET_CLIENT_PLAYER, t.uid.to_le_bytes().to_vec()), (CAUGHT, vec![0])]);
    assert!(t.flying().is_none() && t.has_item(), "caught");
}

#[test]
fn a_boomerang_that_hits_a_player_wears_and_leaves_the_hand() {
    let mut t = ready();
    let before = t.f.b_health();
    t.send([1.0, 0.0, 0.0]);
    t.f.wait(FRAME);
    t.f.wait(FRAME);
    t.f.wait(FRAME);
    assert!(t.f.b_health() < before, "B is hit");
    assert!(t.flying().is_none() && !t.has_item());
    assert_eq!(t.dropped(), [(90.0, true)], "a tenth of its condition, on the player it hit");
}

#[test]
fn a_boomerang_without_a_share_drops_with_a_nameless_one() {
    let mut t = ready();
    let (a, uid) = (player(&t.f.h, 1), t.uid);
    let mut inv = t.f.h.sim.world_mut().get_mut::<PlayerInventory>(a).unwrap();
    let (c, i) = inv.containers.find(uid).unwrap();
    inv.containers.0[c].items[i].ownership = Some(Vec::new());
    t.send([1.0, 0.0, 0.0]);
    for _ in 0..3 {
        t.f.wait(FRAME);
    }
    let w = t.f.h.sim.world_mut();
    let item = w.query::<&WorldItem>().iter(w).find(|i| i.0.itemid == BOOMERANG).expect("dropped").0.clone();
    let saved = crate::item::save::save_item(&item);
    let shares: Vec<_> = saved.ownership.iter().map(|o| (o.username.as_deref(), o.reason.as_deref(), o.amount)).collect();
    assert_eq!(shares, [(None, None, 1)], "TakeOwnershipShare's default(ItemOwnershipShare): null, not empty, strings");
    let again = crate::item::save::load_item(&saved, w.resource::<crate::truth::ItemDefinitions>()).unwrap();
    assert_eq!(crate::item::save::save_item(&again).ownership, saved.ownership, "null survives a load");
}

#[test]
fn a_boomerang_put_away_in_flight_is_gone() {
    let mut t = ready();
    t.send([0.0, 0.0, -1.0]);
    assert!(t.has_item());
    hold(&mut t.f, 0, FRAME);
    t.f.wait(FRAME);
    assert!(!t.has_item(), "used up by SetHeld");
    let inv = t.f.h.sim.world().get::<PlayerInventory>(player(&t.f.h, 1)).unwrap();
    let queued = inv.containers.0.iter().any(|c| crate::loot::nested::lists_removed(c, t.uid));
    assert!(!queued, "SetParent(null) takes it out at once: the purge has nothing left to send");
}
