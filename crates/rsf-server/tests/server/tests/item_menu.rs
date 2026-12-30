//! Item menu commands through the ItemCmd RPC: unwrap, upgrade, wrap, open, gut, frequencies.

use rsf_net::RpcMessage;

use super::gather::{Player, notes, player};
use super::harness::*;
use crate::entity::inventory::PlayerInventory;
use crate::entity::rpc_inventory::ITEM_CMD;
use crate::entity::{NetId, NetIndex};
use crate::gather::give::{GiveReason, create, give_item};
use crate::item::Item;
use crate::item::item_flags::IS_ON;
use crate::item::moves::{BELT, MAIN};
use crate::net::NetCommand;
use crate::truth::ItemDefinitions;
use crate::truth::item_loot::ItemLoots;

pub(super) const SMALL: i32 = -722_241_321;
pub(super) const MEDIUM: i32 = 756_517_185;
pub(super) const PAPER: i32 = 1_094_293_920;
pub(super) const GIFT: i32 = 204_970_153;
const ANCHOVY: i32 = 342_438_846;
const CHARGE: i32 = 1_248_356_124;
const CLOTH: i32 = -858_312_878;
pub(super) const SCRAP: i32 = -932_201_673;
pub(super) const STONES: i32 = -2_099_697_608;

pub(super) fn me(p: &Player) -> bevy_ecs::prelude::Entity {
    p.h.sim.world().resource::<NetIndex>().0[&NetId(A_ID)]
}

/// A new item in the player's inventory; `with` changes it first.
fn give_with(p: &mut Player, itemid: i32, amount: i32, with: impl FnOnce(&mut bevy_ecs::prelude::World, &mut Item)) -> u64 {
    let me = me(p);
    let w = p.h.sim.world_mut();
    let mut item = create(w, itemid, amount).unwrap();
    with(w, &mut item);
    let uid = item.uid;
    give_item(w, me, item, GiveReason::Generic);
    uid
}

fn give(p: &mut Player, itemid: i32, amount: i32) -> u64 {
    give_with(p, itemid, amount, |_, _| {})
}

pub(super) fn cmd(p: &mut Player, uid: u64, command: &str) -> Vec<NetCommand> {
    send_cmd(&mut p.h, uid, command)
}

pub(super) fn send_cmd(h: &mut Harness, uid: u64, command: &str) -> Vec<NetCommand> {
    let mut args = uid.to_le_bytes().to_vec();
    args.extend(u32::try_from(command.len()).unwrap().to_le_bytes());
    args.extend(command.as_bytes());
    let rpc = RpcMessage { entity: A_ID, name_id: ITEM_CMD, args };
    h.send(1, rsf_net::Payload::encode(&rpc).unwrap())
}

fn item(p: &Player, uid: u64) -> Option<Item> {
    p.h.sim.world().get::<PlayerInventory>(me(p)).unwrap().containers.item(uid).cloned()
}

/// How many of `itemid` the main and belt containers hold.
pub(super) fn count(p: &Player, itemid: i32) -> i32 {
    let inv = p.h.sim.world().get::<PlayerInventory>(me(p)).unwrap();
    [MAIN, BELT].iter().flat_map(|&c| &inv.containers.0[c].items).filter(|i| i.itemid == itemid).map(|i| i.amount).sum()
}

/// itemloot.json as the dumper writes it: the small present holds 5 scrap.
pub(super) fn reveal_five_scrap(p: &mut Player) {
    let json = r#"[{"item":"xmas.present.small","unwrapToken":"ownership.xmas","revealList":{"$name":"L","items":[],"subSpawn":[
        {"weight":3,"extraSpawns":0,"category":{"$name":"S","items":[{"itemDef":"item:scrap","amount":5.0,"maxAmount":5.0}],"subSpawn":[]}}]}}]"#;
    p.h.sim.world_mut().resource_mut::<ItemDefinitions>().item_loot = ItemLoots::from_json(json).unwrap();
}

#[test]
fn unwrapping_a_present_uses_one_and_gives_its_reveal_list() {
    let mut p = player();
    reveal_five_scrap(&mut p);
    let uid = give(&mut p, SMALL, 2);
    cmd(&mut p, uid, "unwrap");
    assert_eq!((item(&p, uid).map(|i| i.amount), count(&p, SCRAP)), (Some(1), 5));
    cmd(&mut p, uid, "unwrap");
    assert_eq!((item(&p, uid), count(&p, SCRAP)), (None, 10));
}

#[test]
fn a_command_the_item_does_not_have_changes_nothing() {
    let mut p = player();
    reveal_five_scrap(&mut p);
    let uid = give(&mut p, MEDIUM, 2);
    for c in ["unwrap", "open", "wrap", "upgrade_item", "Gut", "rf_on"] {
        cmd(&mut p, uid, c);
    }
    assert_eq!((item(&p, uid).map(|i| i.amount), count(&p, SCRAP)), (Some(2), 0));
}

#[test]
fn ten_small_presents_become_a_medium_one_and_nine_do_not() {
    let mut p = player();
    let nine = give(&mut p, SMALL, 9);
    cmd(&mut p, nine, "upgrade_item");
    assert_eq!((count(&p, SMALL), count(&p, MEDIUM)), (9, 0));
    give(&mut p, SMALL, 1);
    cmd(&mut p, nine, "upgrade_item");
    assert_eq!((count(&p, SMALL), count(&p, MEDIUM)), (0, 1));
}

#[test]
fn a_stack_is_wrapped_and_unwrapped_in_its_slot() {
    let mut p = player();
    let empty = give(&mut p, PAPER, 1);
    cmd(&mut p, empty, "wrap");
    assert_eq!(count(&p, GIFT), 0, "nothing in the paper");
    let paper = give_with(&mut p, PAPER, 1, |w, paper| {
        let stones = create(w, STONES, 500).unwrap();
        assert!(crate::loot::move_to(w, paper.contents.as_mut().unwrap(), stones).is_none());
    });
    let slot = item(&p, paper).unwrap().position;
    cmd(&mut p, paper, "wrap");
    let inv = p.h.sim.world().get::<PlayerInventory>(me(&p)).unwrap();
    let gift = [MAIN, BELT].iter().flat_map(|&c| &inv.containers.0[c].items).find(|i| i.itemid == GIFT).unwrap().clone();
    assert_eq!((item(&p, paper), gift.position), (None, slot));
    assert_eq!(gift.contents.as_ref().unwrap().items[0].amount, 500);
    cmd(&mut p, gift.uid, "open");
    assert_eq!((count(&p, GIFT), count(&p, STONES)), (0, 500));
}

#[test]
fn a_gutted_fish_gives_every_becoming_item_with_a_notice() {
    let mut p = player();
    let fish = give(&mut p, ANCHOVY, 2);
    p.h.advance(std::time::Duration::from_millis(100)); // the give's own notice goes out
    let out = cmd(&mut p, fish, "Gut");
    assert_eq!(notes(&out), [(CLOTH, 2), (SCRAP, 1)]);
    assert_eq!((count(&p, ANCHOVY), count(&p, CLOTH), count(&p, SCRAP)), (1, 2, 1));
}

#[test]
fn a_charge_takes_a_frequency_and_is_armed_and_disarmed() {
    let mut p = player();
    let charge = give(&mut p, CHARGE, 1);
    let state = |p: &Player| item(p, charge).map(|i| (i.instance_data.as_ref().map_or(0, |d| d.data_int), i.flags & IS_ON)).unwrap();
    cmd(&mut p, charge, "SetFrequency:1234");
    cmd(&mut p, charge, "rf_on");
    assert_eq!(state(&p), (1234, IS_ON));
    cmd(&mut p, charge, "SetFrequency:none");
    assert_eq!(state(&p), (1234, IS_ON), "not a number");
    cmd(&mut p, charge, "rf_off");
    assert_eq!(state(&p), (-1, 0));
}

#[test]
fn a_new_a_split_and_a_loaded_charge_have_the_default_frequency() {
    let mut p = player();
    let charge = give(&mut p, CHARGE, 5);
    let mut charge = item(&p, charge).unwrap();
    let data = |i: &Item| i.instance_data.as_ref().map(|d| d.data_int);
    assert_eq!(data(&charge), Some(-1));
    let defs = p.h.sim.world().resource::<ItemDefinitions>();
    let part = crate::item::give::split_item(defs, &mut charge, 2, 9, None).unwrap();
    assert_eq!(data(&part), Some(-1));
    let mut saved = crate::item::save::save_item(&charge);
    assert_eq!(saved.instance_data.as_ref().map(|d| d.data_int), Some(-1));
    saved.instance_data = None;
    assert_eq!(crate::item::save::load_item(&saved, defs).as_ref().and_then(data), Some(-1), "Item.Load ends in OnItemCreated");
}

#[test]
fn a_loaded_item_keeps_its_saved_instance_data() {
    let p = player();
    let defs = p.h.sim.world().resource::<ItemDefinitions>();
    let loaded = |itemid: i32, saved: Option<(i32, f32)>| {
        let mut proto = crate::item::save::save_item(&Item::new(9, defs.get(itemid).unwrap(), 1, 0));
        proto.instance_data = saved.map(|(data_int, data_float)| Box::new(rsf_proto::generated::protobuf::ItemInstanceData { data_int, data_float, ..Default::default() }));
        crate::item::save::load_item(&proto, defs).unwrap().instance_data.map(|d| (d.data_int, d.data_float))
    };
    assert_eq!(loaded(CHARGE, Some((4711, 0.0))), Some((4711, 0.0)));
    assert_eq!(loaded(CHARGE, Some((0, 0.0))), Some((0, 0.0)), "empty saved data is not missing data");
}
