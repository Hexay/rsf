//! Item contents on the gather harness: a water jug's container and default water (uids in
//! `itemMods` order), drinking it (ItemCmd "consumecontents"), the holstered vessel's
//! `CLIENT_StopFillingSounds`, and contents through save and load.

use rsf_net::{Packet, Payload, RpcMessage};

use super::gather::player;
use super::harness::*;
use crate::entity::inventory::PlayerInventory;
use crate::entity::rpc_inventory::ITEM_CMD;
use crate::entity::{NetId, NetIndex};
use crate::gather::give::{GiveReason, give_item};
use crate::item::save::{load_item, save_item};
use crate::truth::ItemDefinitions;

const JUG: i32 = -119_235_651;
const WATER: i32 = -1_779_180_711;
const DRINK_FX: u32 = 1_520_642_403;
const STOP_FILLING: u32 = 1_937_391_306;

fn give_jug(p: &mut super::gather::Player) -> (u64, Vec<Packet>) {
    let w = p.h.sim.world_mut();
    let me = w.resource::<NetIndex>().0[&NetId(A_ID)];
    let mut jug = crate::item_create::create(w, JUG, 1).unwrap();
    crate::item_create::virgin_spawn(w, &mut jug, false);
    let uid = jug.uid;
    give_item(w, me, jug, GiveReason::Generic);
    let out = p.h.advance(std::time::Duration::from_millis(200));
    (uid, packets(&out, 1))
}

fn jug_water(p: &super::gather::Player, uid: u64) -> Option<i32> {
    let w = p.h.sim.world();
    let me = w.resource::<NetIndex>().0[&NetId(A_ID)];
    let inv = w.get::<PlayerInventory>(me).unwrap();
    let c = inv.containers.item(uid)?.contents.as_deref()?;
    c.items.iter().find(|i| i.itemid == WATER).map(|i| i.amount)
}

#[test]
fn a_new_water_jug_holds_500_water_in_a_container_made_before_its_held_entity() {
    let mut p = player();
    let (uid, out) = give_jug(&mut p);
    let w = p.h.sim.world();
    let me = w.resource::<NetIndex>().0[&NetId(A_ID)];
    let jug = w.get::<PlayerInventory>(me).unwrap().containers.item(uid).cloned().unwrap();
    let c = jug.contents.as_deref().unwrap();
    assert_eq!((c.uid, jug.held_entity, c.items[0].uid), (uid + 1, uid + 2, uid + 3));
    assert_eq!((c.capacity, c.flags, c.max_stack_size, c.allowed_contents), (1, 8, 5000, 2));
    assert_eq!(jug_water(&p, uid), Some(500));
    // HeldEntity.SetOwnerPlayer → SetHeld(false) → BaseLiquidVessel.OnHeldChanged.
    let stop = out.iter().any(|k| matches!(k, Packet::RpcMessage(r) if r.name_id == STOP_FILLING));
    assert!(stop, "{:?}", names(&out));
}

/// A water pistol: 500 water by default, a 250 limit. `Item.MoveToContainer` splits 250 off into the container and
/// the first water is lost, so the content's id is one further.
#[test]
fn default_contents_over_the_containers_limit_are_split() {
    let mut p = player();
    let w = p.h.sim.world_mut();
    let mut jug = crate::item_create::create(w, JUG, 1).unwrap();
    jug.contents.as_deref_mut().unwrap().max_stack_size = 250;
    crate::item_create::virgin_spawn(w, &mut jug, false);
    let c = jug.contents.as_deref().unwrap();
    assert_eq!(c.items.iter().map(|i| (i.uid, i.itemid, i.amount)).collect::<Vec<_>>(), [(jug.uid + 4, WATER, 250)]);
}

#[test]
fn drinking_contents_plays_the_effect_and_uses_50_water() {
    let mut p = player();
    let (uid, _) = give_jug(&mut p);
    let mut args = uid.to_le_bytes().to_vec();
    args.extend(15u32.to_le_bytes());
    args.extend(b"consumecontents");
    let msg = RpcMessage { entity: A_ID, name_id: ITEM_CMD, args }.encode().unwrap();
    let out = packets(&p.h.send(1, msg), 1);
    let fx = out.iter().any(|k| matches!(k, Packet::Effect(e) if e.0.pooledstringid == DRINK_FX));
    assert!(fx, "{:?}", names(&out));
    assert_eq!(jug_water(&p, uid), Some(450));
}

/// BaseLiquidVessel.DoDrink only marks the containers: the next InventoryUpdate sends them.
#[test]
fn a_drink_from_the_held_jug_goes_out_with_the_next_inventory_update() {
    let mut p = player();
    let (uid, _) = give_jug(&mut p);
    let w = p.h.sim.world_mut();
    let me = w.resource::<NetIndex>().0[&NetId(A_ID)];
    let name_id = w.resource::<crate::truth::StringPool>().get("DoDrink");
    let mut inv = w.get_mut::<PlayerInventory>(me).unwrap();
    inv.active_item = uid;
    let held = inv.containers.item(uid).unwrap().held_entity;
    let updates = |ps: &[Packet]| ps.iter().filter(|k| matches!(k, Packet::RpcMessage(r) if r.name_id == crate::entity::inventory::UPDATED_ITEM_CONTAINER)).count();
    let msg = RpcMessage { entity: held, name_id, args: Vec::new() }.encode().unwrap();
    let out = packets(&p.h.send(1, msg), 1);
    assert_eq!((jug_water(&p, uid), updates(&out)), (Some(450), 0));
    let out = packets(&p.h.advance(std::time::Duration::from_millis(200)), 1);
    assert!(updates(&out) > 0, "{:?}", names(&out));
}

/// BaseLiquidVessel.ThrowContents: all of slot 0 becomes a WaterBall, the 3P effect plays.
#[test]
fn throwing_contents_empties_the_jug_into_a_water_ball() {
    let mut p = player();
    let (uid, _) = give_jug(&mut p);
    let w = p.h.sim.world();
    let me = w.resource::<NetIndex>().0[&NetId(A_ID)];
    let held = w.get::<PlayerInventory>(me).unwrap().containers.item(uid).unwrap().held_entity;
    let ball = w.resource::<crate::truth::Prefabs>().id_of("assets/prefabs/weapons/waterbucket/waterball.prefab");
    let fx = w.resource::<crate::truth::StringPool>().get("assets/prefabs/weapons/waterbucket/effects/waterthrow3p.prefab");
    let vessel = w.get::<crate::entity::Networkable>(w.resource::<NetIndex>().0[&NetId(held)]).map(|n| n.prefab_id);
    let msg = RpcMessage { entity: held, name_id: 3_038_767_821, args: Vec::new() }.encode().unwrap();
    let out = packets(&p.h.send(1, msg), 1);
    assert_eq!(jug_water(&p, uid), Some(0), "listed until DoRemoves");
    p.h.advance(std::time::Duration::from_secs(1));
    assert_eq!(jug_water(&p, uid), None);
    let snapshot = |id: Option<u32>| {
        out.iter().any(|k| matches!(k, Packet::Entities(e) if e.entity.base_networkable.as_ref().map(|b| b.prefab_id) == id))
    };
    // The harness truth may lack the ball's prefab and the effect's string.
    let spawned = ball.is_none() || snapshot(ball);
    let played = fx == 0 || out.iter().any(|k| matches!(k, Packet::Effect(e) if e.0.pooledstringid == fx));
    assert!(snapshot(vessel) && spawned && played, "{:?}", names(&out));
}

/// Vanilla in alloweditems-bait-s10: updates 0.1 s after the drop and 0.1 s after the heartbeat that takes the water out.
#[test]
fn a_vessel_dropped_after_a_throw_is_sent_again_once_its_empty_water_is_removed() {
    const UPDATE_ITEM: u32 = 7_500_001;
    let mut p = player();
    p.h.sim.world_mut().resource_mut::<crate::truth::StringPool>().insert("UpdateItem", UPDATE_ITEM);
    let updates = |out: &[Packet]| out.iter().filter(|k| matches!(k, Packet::RpcMessage(r) if r.name_id == UPDATE_ITEM)).count();
    let mut dropped = |throw: bool| {
        let (uid, _) = give_jug(&mut p);
        p.h.advance(std::time::Duration::from_secs(1));
        let w = p.h.sim.world();
        let me = w.resource::<NetIndex>().0[&NetId(A_ID)];
        let held = w.get::<PlayerInventory>(me).unwrap().containers.item(uid).unwrap().held_entity;
        if throw {
            p.h.send(1, RpcMessage { entity: held, name_id: 3_038_767_821, args: Vec::new() }.encode().unwrap());
        }
        let mut n = updates(&packets(&p.h.send(1, super::item_physics::drop_cmd(uid)), 1));
        for _ in 0..30 {
            n += updates(&packets(&p.h.advance(std::time::Duration::from_millis(50)), 1));
        }
        let mut items = p.h.sim.world_mut().query::<&crate::entity::world_item::WorldItem>();
        let left = items.iter(p.h.sim.world()).find(|i| i.0.uid == uid).unwrap().0.contents.as_deref().unwrap().items.len();
        (n, left)
    };
    assert_eq!(dropped(false), (1, 1));
    assert_eq!(dropped(true), (2, 0));
}

#[test]
fn contents_survive_save_and_load() {
    let mut p = player();
    let (uid, _) = give_jug(&mut p);
    let w = p.h.sim.world();
    let me = w.resource::<NetIndex>().0[&NetId(A_ID)];
    let jug = w.get::<PlayerInventory>(me).unwrap().containers.item(uid).cloned().unwrap();
    let saved = save_item(&jug);
    let loaded = load_item(&saved, w.resource::<ItemDefinitions>()).unwrap();
    // ItemContainer.Load ends in `dirty = true`; the jug's own mark went with the last inventory send
    assert!(loaded.contents.as_deref().unwrap().dirty);
    let settled = |c: &crate::item::ItemContainer| crate::item::ItemContainer { dirty: false, unsent: false, ..c.clone() };
    assert_eq!(loaded.contents.as_deref().map(settled), jug.contents.as_deref().map(settled));
    assert_eq!(save_item(&loaded), saved);
}
