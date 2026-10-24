//! Key locks (deploy locks, keys crafted from the lock open for their holder) and locks on a
//! box and a cupboard (the loot panel and `CanAdministrate` ask the lock).

use std::time::Duration;

use super::base_fixture::*;
use super::base_harness::*;
use super::base_lock::{deploy_lock, deploy_lock_packets};
use super::building::id_of;
use super::building_harness::commands;
use super::privilege::{cupboard, entity, privilege_of};
use crate::base::door::RPC_OPEN_DOOR;
use crate::base::flags::{LOCKED, OPEN};
use crate::base::key_lock::{RPC_CREATE_KEY, RPC_UNLOCK};
use crate::entity::inventory::PlayerInventory;
use crate::loot::panel::RPC_OPEN_LOOT;

fn key_code(b: &super::building_harness::Builder, l: u64) -> i32 {
    let w = b.h.sim.world();
    match &w.get::<crate::base::lock::LockState>(entity(b, l).unwrap()).unwrap().kind {
        crate::base::lock::Kind::Key(k) => k.key_code,
        crate::base::lock::Kind::Code(_) => panic!("a code lock"),
    }
}

#[test]
fn a_key_lock_locks_at_deploy_and_its_key_opens_for_another_player() {
    let (mut b, f) = base(0.0, 0.0, 110);
    let (d, out) = door(&mut b, &f);
    let id = id_of(&d);
    stand(&mut b, 1, out);
    let (lock, _) = deploy_lock_packets(&mut b, "lock.key", KEY_LOCK, id);
    let l = id_of(&lock);
    assert_ne!(flags_of(&lock) & LOCKED, 0, "OnDeployed locks for the deployer");
    assert_eq!(lock.owner_info.as_deref().map(|o| o.steamid), Some(7));
    let code = key_code(&b, l);
    assert!((1..100_000).contains(&code));

    let p2 = second_player(&mut b, out);
    rpc_from(&mut b, 2, id, RPC_OPEN_DOOR, Vec::new());
    assert_eq!(world_flags(&b, id) & OPEN, 0, "no key");

    let ps = rpc(&mut b, l, RPC_CREATE_KEY, Vec::new());
    let add = format!("note.craft_add \"1\" \"{DOOR_KEY}\" \"1\" \"0\"");
    assert!(commands(&ps).contains(&add), "{:?}", commands(&ps));
    for _ in 0..10 {
        b.h.advance(Duration::from_millis(100));
    }
    let key = {
        let w = b.h.sim.world();
        let inv = w.get::<PlayerInventory>(b.player()).unwrap();
        let k = inv.containers.0.iter().flat_map(|c| &c.items).find(|i| i.itemid == DOOR_KEY);
        k.expect("the crafted key").clone()
    };
    assert_eq!(key.instance_data.as_ref().map(|d| d.data_int), Some(code));
    assert_eq!(b.amount(-151_838_493), 0, "foundation + doorway 85, the key 25");

    // Handed to player 2, the key opens.
    let me = b.player();
    let w = b.h.sim.world_mut();
    let mut inv = w.get_mut::<PlayerInventory>(me).unwrap();
    let (c, _) = inv.containers.find(key.uid).unwrap();
    let k = inv.containers.0[c].remove(key.uid).unwrap();
    w.resource_scope(|w, defs: bevy_ecs::prelude::Mut<crate::truth::ItemDefinitions>| {
        let mut inv = w.get_mut::<PlayerInventory>(p2).unwrap();
        inv.containers.give(&defs, k, None).unwrap();
    });
    rpc_from(&mut b, 2, id, RPC_OPEN_DOOR, Vec::new());
    assert_eq!(world_flags(&b, id) & OPEN, OPEN);
    rpc_from(&mut b, 2, l, RPC_UNLOCK, Vec::new());
    assert_eq!(world_flags(&b, l) & LOCKED, 0, "a key holder may unlock");
}

#[test]
fn a_locked_box_refuses_the_loot_panel_to_others() {
    let (mut b, f) = base(1.5, 0.0, 50);
    let (bx, _) = deploy(&mut b, &f, "box.wooden", WOODBOX, origin_offset());
    let id = id_of(&bx);
    let l = id_of(&deploy_lock(&mut b, "lock.code", CODE_LOCK, id));
    let mut code = string_arg("4321");
    code.push(0);
    rpc(&mut b, l, crate::base::code_lock::RPC_CHANGE_CODE, code);
    let at = b.h.sim.world().get::<crate::entity::Transform>(b.player()).unwrap().position;
    second_player(&mut b, at);
    let ps = rpc_from(&mut b, 2, id, RPC_OPEN_LOOT, Vec::new());
    let toast = "gametip.showtoast_translated \"5\" \"error_containerlocked\" \"Container locked\" \"False\"";
    assert!(commands(&ps).iter().any(|c| c == toast), "{:?}", commands(&ps));
    assert!(rpcs(&ps, &b, "RPC_OpenLootPanel").is_empty());
    let ps = rpc(&mut b, id, RPC_OPEN_LOOT, Vec::new());
    assert_eq!(rpcs(&ps, &b, "RPC_OpenLootPanel").len(), 1, "the code's owner loots");
    // A box with a lock is not picked up.
    hold_item(&mut b, "hammer");
    let ps = rpc(&mut b, id, crate::base::pickup::RPC_PICKUP_START, Vec::new());
    let mut want = string_arg("pickuperrors_itemhaslock");
    want.extend(string_arg("box.wooden"));
    assert_eq!(rpcs(&ps, &b, "Client_ShowFormattedErrorToast")[0].args, want);
}

#[test]
fn a_locked_cupboard_refuses_authorizing_without_the_code() {
    let (mut b, f) = base(1.5, 0.0, 50);
    let (tc, _) = cupboard(&mut b, &f);
    let l = id_of(&deploy_lock(&mut b, "lock.code", CODE_LOCK, tc));
    let mut code = string_arg("4321");
    code.push(0);
    rpc(&mut b, l, crate::base::code_lock::RPC_CHANGE_CODE, code);
    let at = b.h.sim.world().get::<crate::entity::Transform>(b.player()).unwrap().position;
    second_player(&mut b, at);
    let add = crate::privilege::rpc::ADD_AUTHORIZE;
    let ps = rpc_from(&mut b, 2, tc, add, 8u64.to_le_bytes().to_vec());
    assert!(privilege_of(&ps, tc).is_none(), "CanAdministrate: the lock refuses");
    let ps = rpc(&mut b, tc, add, 8u64.to_le_bytes().to_vec());
    let users: Vec<u64> = privilege_of(&ps, tc).unwrap().users.iter().map(|u| u.userid).collect();
    assert_eq!(users, vec![7, 8]);
}
