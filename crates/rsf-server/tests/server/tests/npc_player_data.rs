//! The `basePlayer` of an NPC spawned while the server runs: accept-shop-v1's keeper 24905 as vanilla first sent it (bot
//! id, name, belt, wear, model state, vending ref), its disk record, and the bot ids' reuse.

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use rsf_net::Packet;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, UpdateItemContainer};
use rsf_proto::{Limits, Message};
use serde_json::{Value, json};

use super::damage_fixture::truth_files;
use super::harness::{Harness, packets};
use super::held_tools::SCRAP;
use super::rentable_machine::Market;
use super::rentable_shop::VICTORY;
use crate::base::flags::RESERVED11;
use crate::entity::inventory::UPDATED_ITEM_CONTAINER;
use crate::entity::player_cleanup::BotIds;
use crate::entity::save::{SaveInfo, save};
use crate::entity::spawn::create_entity;
use crate::entity::{NetIds, Networkable, Transform};
use crate::math::Vec3;
use crate::net::ConnId;
use crate::npc::shopkeeper::VendingRef;
use crate::sim::Content;
use crate::spawn_group::NpcDefs;
use crate::spawn_group::loadout::{LoadItem, Loadout, NpcDef};
use crate::truth::StringPool;
use crate::world::sav::SavFile;

pub(super) const KEEPER: u32 = 2_404_773_048;
pub(super) const SCIENTIST: u32 = 0x7712_0101;
const MACHINE: u32 = 0x7712_0102;
const WEAR: [(&str, i32); 5] =
    [("burlap.headwrap", 1_877_339_384), ("shirt.tanktop", 1_608_640_313), ("pants", 237_239_288), ("shoes.boots", -1_549_739_227), ("burlap.gloves", 1_366_282_552)];
/// `ProtoBuf.Entity` at t 1798528041.98786 of the recording, `created_this_frame` left out.
pub(super) const VANILLA: &str = "0a1008c9c201108d8af8810118b8d9d7fa081296808080000a0f0d00da8ebe15007faa3e1d0030c83e252b8669421ac2818080000a023236101a1a9781808000128f8080800008cbc20110061d00007041200528011afc8080800008ccc20110081d00007041200328014802a2068c8080800008cdc20110f8d997ff062001a2068e8080800008cec20110b9ce87ff0518012001a2068d8080800008cfc20110f8f78f7118022001a206938080800008d0c20110a5b6839dfaffffffff0118032001a2068e8080800008d1c20110b8a2bf8b051804200132820058047d000080bf8501000080bf8d01000080bfea0100c5022b8669c2520408a9bb01c2010515098c5242c2040408c6c201";

pub(super) fn vanilla() -> ProtoEntity {
    ProtoEntity::decode_exact(&crate::animal::pins::hex(VANILLA), Limits::NONE).unwrap()
}

pub(super) fn harness() -> Harness {
    started(None)
}

pub(super) fn started(save: Option<SavFile>) -> Harness {
    started_on(save, crate::physics::Physics::empty())
}

pub(super) fn started_on(save: Option<SavFile>, physics: crate::physics::Physics) -> Harness {
    let mut files = truth_files();
    let mut list: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    for (id, path, chain) in [
        (KEEPER, "keeper", vec!["NPCShopKeeper", "NPCPlayer", "BasePlayer", "BaseCombatEntity", "BaseEntity"]),
        (SCIENTIST, "scientist", vec!["ScientistNPC", "HumanNPC", "NPCPlayer", "BasePlayer", "BaseCombatEntity", "BaseEntity"]),
        (MACHINE, "machine", vec!["InvisibleVendingMachine", "NPCVendingMachine", "VendingMachine", "BaseCombatEntity", "BaseEntity"]),
    ] {
        list.push(json!({"prefabID": id, "path": format!("assets/test/{path}.prefab"), "type": chain[0], "typeChain": chain,
            "fields": {"startHealth": 115.0}, "flags": 0}));
    }
    files[1] = Value::Array(list).to_string();
    let mut items: Vec<Value> = serde_json::from_str(&files[3]).unwrap();
    for (name, id) in WEAR {
        items.push(json!({"itemid": id, "shortname": name, "stackable": 1, "flags": "0", "itemType": "Generic", "category": "Attire",
            "components": [{"$type": "ItemModWearable"}]}));
    }
    files[3] = Value::Array(items).to_string();
    let content = Content { truth: crate::truth::parse(&files).unwrap(), physics: Some(physics), save, ..Default::default() };
    let mut h = Harness::with_content(|_| {}, content);
    let item = |(name, _): (&str, i32)| LoadItem { shortname: name.into(), amount: 1.0, skin: 0, blueprint: false };
    let kit = Loadout { strip: [true; 3], items: [Vec::new(), Vec::new(), WEAR.map(item).into()], ..Default::default() };
    h.sim.world_mut().insert_resource(NpcDefs(HashMap::from([(KEEPER, NpcDef { loadouts: vec![kit], ..Default::default() })])));
    h.join(1, 7);
    h
}

pub(super) fn spawn_npc(w: &mut World, prefab: u32) -> Entity {
    create_entity(w, prefab, Vec3::new(0.0, 5.0, 0.0), Vec3::ZERO).unwrap()
}

pub(super) fn seen(w: &World, e: Entity, time: f32) -> ProtoEntity {
    save(w, e, SaveInfo { for_connection: ConnId(1), time, frame: 0, for_disk: false, real: None }).unwrap()
}

#[test]
fn a_spawned_keeper_is_sent_as_vanilla_sent_it() {
    let want = vanilla();
    let mut h = harness();
    let w = h.sim.world_mut();
    let machine = create_entity(w, MACHINE, Vec3::new(0.0, 5.0, 0.0), Vec3::ZERO).unwrap();
    // the state vanilla was in: its counter at the keeper's uid, 26 the next bot id
    let uid = want.base_networkable.as_ref().unwrap().uid;
    w.resource_mut::<NetIds>().take_next_as(uid.0);
    w.insert_resource(BotIds { free_bot_ids: Vec::new(), bot_id_counter: 26 });
    let keeper = spawn_npc(w, KEEPER);
    assert_eq!(w.get::<Networkable>(keeper).unwrap().id.0, uid.0);
    let got = seen(w, keeper, want.base_entity.as_ref().unwrap().time);
    assert_eq!(got.base_player, want.base_player);
    let machine = w.get::<Networkable>(machine).unwrap().id.0;
    assert_eq!(got.shop_keeper.expect("shopKeeper").vending_ref.0, machine);
}

/// NPCShopKeeper.PostInitShared: the machine within 1 m, which hears of it (Reserved11).
#[test]
fn a_spawned_keeper_takes_the_machine_it_stands_at() {
    for (away, linked) in [(0.0, true), (5.0, false)] {
        let mut h = harness();
        let w = h.sim.world_mut();
        let machine = create_entity(w, MACHINE, Vec3::new(away, 5.0, 0.0), Vec3::ZERO).unwrap();
        let keeper = spawn_npc(w, KEEPER);
        assert_eq!(w.get::<VendingRef>(keeper).map(|r| r.0), linked.then_some(machine));
        assert_eq!(crate::deployable::ctx::flags(w, machine) & RESERVED11 != 0, linked);
    }
}

#[test]
fn the_keepers_disk_record_has_its_main_metabolism_and_crafter() {
    let mut h = harness();
    let w = h.sim.world_mut();
    let keeper = spawn_npc(w, KEEPER);
    let bp = save(w, keeper, SaveInfo::disk(65.0, 0)).unwrap().base_player.expect("basePlayer");
    let inv = bp.inventory.expect("inventory");
    assert_eq!(inv.inv_main.expect("main").slots, 24);
    assert_eq!(inv.inv_wear.unwrap().contents.len(), 5);
    let m = bp.metabolism.expect("metabolism");
    assert!((60.0..=250.0).contains(&m.calories), "a rolled value: {}", m.calories);
    assert_eq!(m.health, w.get::<crate::combat::hurt::Combat>(keeper).unwrap().health);
    assert!(bp.item_crafter.is_some() && bp.respawn_id.is_none() && bp.current_life.is_none());
    assert_eq!(bp.mortar_cooldown, -65.0);
}

#[test]
fn a_scientist_has_its_types_name_and_a_viewer_who_is_no_admin_not_its_health() {
    let mut h = harness();
    let w = h.sim.world_mut();
    let e = spawn_npc(w, SCIENTIST);
    let got = seen(w, e, 1.0);
    assert_eq!(got.base_player.unwrap().name.as_deref(), Some("Scientist"));
    assert_eq!(got.base_combat.unwrap().health, 100.0);
    let combat = w.get::<crate::combat::hurt::Combat>(e).unwrap().health;
    assert_eq!(combat, 115.0);
}

#[test]
fn the_group_gets_a_spawned_keepers_belt_and_wear() {
    let mut h = harness();
    let me = super::damage_fixture::player(&h, 1);
    let at = h.sim.world().get::<Transform>(me).unwrap().position;
    h.wake(1, at);
    let keeper = create_entity(h.sim.world_mut(), KEEPER, at, Vec3::ZERO).unwrap();
    let id = h.sim.world().get::<Networkable>(keeper).unwrap().id.0;
    let out = h.advance_updates();
    let containers: Vec<_> = packets(&out, 1)
        .iter()
        .filter_map(|p| match p {
            Packet::RpcMessage(r) if r.entity == id && r.name_id == UPDATED_ITEM_CONTAINER => UpdateItemContainer::decode(&r.args, Limits::NONE).ok(),
            _ => None,
        })
        .map(|u| u.r#type)
        .collect();
    assert_eq!(containers, [1, 2], "belt, then wear; its main goes to nobody");
}

#[test]
fn a_keeper_cheers_a_sale() {
    const START: u32 = 7_100_091;
    let mut m = Market::new();
    m.s.w().resource_mut::<StringPool>().insert("Client_StartGesture", START);
    m.selling(SCRAP);
    let b = m.b;
    m.give(b, SCRAP, 20);
    let out = m.buy(2, 1);
    let cheers: Vec<_> = out.iter().filter_map(|p| if let Packet::RpcMessage(r) = p { (r.name_id == START).then_some(&r.args[..]) } else { None }).collect();
    assert_eq!(cheers, [&VICTORY.to_le_bytes()[..]]);
}

#[test]
fn an_admins_entity_spawn_dresses_a_keeper() {
    let mut h = harness();
    crate::conn::connection_mut(h.sim.world_mut(), ConnId(1)).unwrap().auth_level = 2;
    let out = super::death_marker::console(&mut h, 1, "entity.spawn keeper 0,5,0");
    let w = h.sim.world_mut();
    let mut q = w.query::<(Entity, &Networkable)>();
    let e = q.iter(w).find(|(_, n)| n.prefab_id == KEEPER).map(|(e, _)| e);
    let e = e.unwrap_or_else(|| panic!("no keeper: {:?}", packets(&out, 1)));
    let bp = seen(w, e, 1.0).base_player.expect("its BasePlayer");
    assert_eq!(bp.inventory.unwrap().inv_wear.unwrap().contents.len(), WEAR.len());
}

/// `BasePlayer.ToString`: a keeper without a name shows its bot id twice.
#[test]
fn an_admins_entity_spawn_names_the_npc_it_made() {
    for (file, prefab, name) in [("keeper", KEEPER, None), ("scientist", SCIENTIST, Some("Scientist"))] {
        let mut h = harness();
        crate::conn::connection_mut(h.sim.world_mut(), ConnId(1)).unwrap().auth_level = 2;
        let out = super::death_marker::console(&mut h, 1, &format!("entity.spawn {file} 0,5,0"));
        let w = h.sim.world_mut();
        let mut q = w.query::<(Entity, &Networkable)>();
        let e = q.iter(w).find(|(_, n)| n.prefab_id == prefab).map(|(e, _)| e).unwrap();
        let id = seen(w, e, 1.0).base_player.unwrap().userid;
        let name = name.map_or_else(|| id.to_string(), str::to_owned);
        let replies: Vec<String> = packets(&out, 1).into_iter().filter_map(|p| if let Packet::ConsoleMessage(m) = p { Some(m.0) } else { None }).collect();
        let want = format!("spawned {name}[{id}] at ");
        assert!(replies.iter().any(|r| r.starts_with(&want)), "{want}: {replies:?}");
    }
}

/// ServerInit's `Greeting` invoke, 5..10 s after the spawn.
#[test]
fn a_spawned_keeper_waves_at_a_player() {
    const EVENT: u32 = 7_100_092;
    let mut h = harness();
    let me = super::damage_fixture::player(&h, 1);
    let at = h.sim.world().get::<Transform>(me).unwrap().position;
    h.wake(1, at);
    let w = h.sim.world_mut();
    w.resource_mut::<StringPool>().insert("ClientNotifyShopEvent", EVENT);
    create_entity(w, KEEPER, Vec3::new(at.x, at.y, at.z - 4.0), Vec3::ZERO).unwrap();
    let waved = (0..11).any(|_| {
        let out = h.advance(std::time::Duration::from_secs(1));
        packets(&out, 1).iter().any(|p| matches!(p, Packet::RpcMessage(r) if r.name_id == EVENT && r.args == [4, 0, 0, 0]))
    });
    assert!(waved);
}

/// `KillSelf` is `entity.Kill()`, no death: nothing is left of it.
#[test]
fn an_npc_its_own_brain_kills_leaves_no_corpse() {
    let mut h = harness();
    let w = h.sim.world_mut();
    let others = |w: &World| w.resource::<crate::entity::NetIndex>().0.len();
    let before = others(w);
    let e = spawn_npc(w, KEEPER);
    crate::npc::brain::events_api::kill(w, e);
    assert!(w.get_entity(e).is_ok(), "gone with the brain frame, not inside it");
    crate::npc::brain::events_api::flush(w);
    assert!(w.get_entity(e).is_err());
    assert_eq!(others(w), before);
}

#[test]
fn a_killed_npcs_bot_id_goes_to_the_next_one() {
    let mut h = harness();
    let w = h.sim.world_mut();
    let id = |w: &World, e: Entity| seen(w, e, 1.0).base_player.unwrap().userid;
    let [a, b] = [(); 2].map(|()| spawn_npc(w, KEEPER));
    let first = id(w, a);
    assert_eq!(id(w, b), first + 1);
    crate::entity::kill::kill(w, a);
    let c = spawn_npc(w, KEEPER);
    let d = spawn_npc(w, KEEPER);
    assert_eq!((id(w, c), id(w, d)), (first, first + 2));
    assert!(w.get::<Transform>(c).is_some());
}
