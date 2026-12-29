//! NPCs (`crate::npc`) on the damage fixture: a pinned scarecrow spawned from its snapshot takes a
//! player's hit scaled as `ScarecrowNPC.Hurt` does and flinches; killed, it drops its corpse with
//! its clothes and is killed on the next frame with its held entity; the corpse is lootable 2 s
//! later.

use bevy_ecs::prelude::Entity;
use rsf_proto::generated::global::{ItemContainerId, ItemId, NetworkableId};
use rsf_proto::generated::protobuf::{
    BaseCombat, BaseEntity, BaseNetworkable, BasePlayer, Entity as ProtoEntity, Item, ItemContainer, ParentInfo,
    PlayerInventory,
};
use rsf_proto::generated::unityengine::Vector3;
use serde_json::{Value, json};

use super::damage_fixture::{Fight, player, truth_files};
use super::harness::packets;
use crate::base::flags::{BUSY, ON};
use crate::combat::corpse::PlayerCorpse;
use crate::combat::hit::HitInfo;
use crate::combat::{damage, hurt::Combat};
use crate::entity::invoke::Invoke;
use crate::entity::invoke_handler::{self, InvokeHandler};
use crate::entity::{NetId, NetIndex, Networkable, held, held_port, invoke_lockstep};
use crate::sim::Content;
use crate::truth::{ItemDefinitions, StringPool};
use crate::weapons::chainsaw;

const SCARECROW: u32 = 3_473_349_223;
const CORPSE: u32 = 2_400_390_439;
const SICKLE: u32 = 124_547_093;
const CHAINSAW: u32 = 1_802_634_117;
const NPC: u64 = 900_000;
const HELD: u64 = 900_010;

fn content() -> Content {
    let mut files = truth_files();
    let mut e: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    e.push(json!({"prefabID": SCARECROW, "path": "assets/prefabs/npc/scarecrow/scarecrow.prefab", "type": "ScarecrowNPC",
        "typeChain": ["ScarecrowNPC", "NPCPlayer", "BasePlayer", "BaseCombatEntity", "BaseEntity"],
        "fields": {"startHealth": 200.0, "sendsHitNotification": true}}));
    e.push(json!({"prefabID": CORPSE, "path": "assets/prefabs/npc/murderer/murderer_corpse.prefab", "type": "NPCPlayerCorpse",
        "typeChain": ["NPCPlayerCorpse", "PlayerCorpse", "LootableCorpse", "BaseCorpse", "BaseCombatEntity", "BaseEntity"],
        "fields": {"startHealth": 100.0}}));
    e.push(json!({"prefabID": SICKLE, "path": "assets/prefabs/weapons/sickle/sickle.entity.prefab", "type": "BaseMelee",
        "typeChain": ["BaseMelee", "AttackEntity", "HeldEntity", "BaseEntity"], "fields": {}}));
    e.push(json!({"prefabID": CHAINSAW, "path": "assets/prefabs/weapons/chainsaw/chainsaw.entity.prefab", "type": "Chainsaw",
        "typeChain": ["Chainsaw", "BaseMelee", "AttackEntity", "HeldEntity", "BaseEntity"],
        "fields": {"ammo": 5, "attackSpacing": 0.75, "fuelPerSec": 1.0}}));
    files[1] = Value::Array(e).to_string();
    Content { truth: crate::truth::parse(&files).unwrap(), ..Default::default() }
}

fn snapshot(f: &Fight, wood: i32) -> ProtoEntity {
    let p = f.a_pos;
    let wear = ItemContainer {
        uid: ItemContainerId(NPC + 2),
        slots: 8,
        contents: vec![Item { uid: ItemId(NPC + 3), itemid: wood, amount: 1, ..Default::default() }],
        ..Default::default()
    };
    ProtoEntity {
        base_networkable: Some(Box::new(BaseNetworkable { uid: NetworkableId(NPC), group: 0, prefab_id: SCARECROW })),
        base_entity: Some(Box::new(BaseEntity { pos: Vector3 { x: p.x + 2.0, y: p.y, z: p.z }, ..Default::default() })),
        base_combat: Some(Box::new(BaseCombat { state: 0, health: 200.0, ..Default::default() })),
        base_player: Some(Box::new(BasePlayer {
            userid: 5,
            name: Some("5".into()),
            inventory: Some(Box::new(PlayerInventory { inv_wear: Some(Box::new(wear)), ..Default::default() })),
            ..Default::default()
        })),
        ..Default::default()
    }
}

fn by_id(f: &Fight, id: u64) -> Option<Entity> {
    f.h.sim.world().resource::<NetIndex>().0.get(&NetId(id)).copied()
}

#[test]
fn a_scarecrow_takes_scaled_hits_flinches_and_dies_into_its_corpse() {
    let mut f = Fight::with(content());
    let wood = f.h.sim.world().resource::<crate::truth::ItemDefinitions>().by_name("wood").unwrap().itemid;
    let msg = snapshot(&f, wood);
    let a = player(&f.h, 1);
    let w = f.h.sim.world_mut();
    let group = w.get::<Networkable>(a).unwrap().group;
    let mut msg = msg;
    msg.base_networkable.as_mut().unwrap().group = group.unwrap();
    crate::npc::spawn::spawn(w, NPC, SCARECROW, msg, None);
    let npc = w.resource::<NetIndex>().0[&NetId(NPC)];
    let held = ProtoEntity {
        parent: Some(Box::new(ParentInfo { uid: NetworkableId(NPC), bone: 1 })),
        ..Default::default()
    };
    crate::npc::spawn::spawn(w, HELD, SICKLE, held, Some(npc));
    let at = w.get::<crate::entity::Transform>(npc).unwrap().position.into();
    let mut hit = HitInfo::new_damage(Some(a), npc, damage::BULLET, 100.0, at, at);
    crate::melee::on_attacked(w, npc, &mut hit);
    assert_eq!(w.get::<Combat>(npc).unwrap().health, 175.0, "a player's body hit × scarecrow_body_dmg_modifier");
    let out = packets(&f.wait(0.1), 1);
    let pool = f.h.sim.world().resource::<StringPool>().clone();
    let signal = pool.get("SignalFromServerEx");
    assert!(out.iter().any(|p| matches!(p, rsf_net::Packet::RpcMessage(r) if r.name_id == signal && r.entity == NPC)), "a flinch");
    let w = f.h.sim.world_mut();
    let mut hit = HitInfo::new_damage(Some(a), npc, damage::BULLET, 1000.0, at, at);
    crate::melee::on_attacked(w, npc, &mut hit);
    assert!(w.get::<Combat>(npc).unwrap().dead);
    let mut q = w.query::<(&Networkable, &PlayerCorpse)>();
    let (n, c) = q.iter(w).next().map(|(n, c)| (n.clone(), c.clone())).expect("a corpse");
    assert_eq!(n.prefab_id, CORPSE);
    assert_eq!((c.player_name.as_str(), c.player_steam_id, c.parent.0), ("Scarecrow", 5, NPC));
    assert_eq!(c.containers[1].items.iter().map(|i| i.itemid).collect::<Vec<_>>(), vec![wood], "its clothes");
    let out = packets(&f.wait(0.1), 1);
    assert!(out.iter().any(|p| matches!(p, rsf_net::Packet::RpcMessage(r) if r.name_id == signal && r.entity == NPC)), "the killing hit flinches: KillMessage runs later");
    assert!(by_id(&f, NPC).is_none() && by_id(&f, HELD).is_none(), "killed with its held entity");
    let corpse = by_id(&f, n.id.0).unwrap();
    let w = f.h.sim.world();
    let left = w.get::<crate::combat::corpse_loot::LootableAt>(corpse).unwrap().0 - w.resource::<crate::sim::SimTime>().seconds();
    assert!((1.8..=2.0).contains(&left), "SetLootableIn(2): {left} s left");
}

#[test]
fn a_dying_scarecrow_sends_its_emptied_belt_and_clothes_before_it_goes() {
    use crate::item::moves::{BELT, WEAR};
    let mut f = Fight::with(content());
    let wood = f.h.sim.world().resource::<ItemDefinitions>().by_name("wood").unwrap().clone();
    let mut msg = snapshot(&f, wood.itemid);
    let a = player(&f.h, 1);
    let w = f.h.sim.world_mut();
    msg.base_networkable.as_mut().unwrap().group = w.get::<Networkable>(a).unwrap().group.unwrap();
    crate::npc::spawn::spawn(w, NPC, SCARECROW, msg, None);
    let npc = w.resource::<NetIndex>().0[&NetId(NPC)];
    let mut inv = crate::entity::inventory::PlayerInventory::server_init(&mut w.resource_mut::<crate::entity::NetIds>());
    for k in [BELT, WEAR] {
        inv.containers.0[k].items.push(crate::item::Item::new(HELD + k as u64, &wood, 1, 0));
    }
    w.entity_mut(npc).insert(inv);
    crate::entity::inventory::server_update(w, npc);
    f.wait(0.1);
    packets(&f.wait(0.1), 1);
    let w = f.h.sim.world_mut();
    let at = w.get::<crate::entity::Transform>(npc).unwrap().position.into();
    let mut hit = HitInfo::new_damage(Some(a), npc, damage::BULLET, 1000.0, at, at);
    crate::melee::on_attacked(w, npc, &mut hit);
    let mut sent: Vec<String> = packets(&f.wait(0.1), 1)
        .iter()
        .filter_map(|p| match p {
            rsf_net::Packet::RpcMessage(r) if r.entity == NPC && r.name_id == crate::entity::inventory::UPDATED_ITEM_CONTAINER => Some("container".into()),
            rsf_net::Packet::EntityDestroy(d) if d.id == NPC => Some("destroyed".into()),
            _ => None,
        })
        .collect();
    sent.truncate(3);
    assert_eq!(sent, ["container", "container", "destroyed"], "belt, wear: DeferredServerUpdate runs before KillMessage");
}

#[test]
fn a_scarecrow_equipping_a_chainsaw_runs_its_engine_without_burning_fuel() {
    let mut f = Fight::with(content());
    let wood = f.h.sim.world().resource::<ItemDefinitions>().by_name("wood").unwrap().clone();
    let mut msg = snapshot(&f, wood.itemid);
    let a = player(&f.h, 1);
    let w = f.h.sim.world_mut();
    msg.base_networkable.as_mut().unwrap().group = w.get::<Networkable>(a).unwrap().group.unwrap();
    crate::npc::spawn::spawn(w, NPC, SCARECROW, msg, None);
    let npc = w.resource::<NetIndex>().0[&NetId(NPC)];
    let id = held::spawn(w, CHAINSAW, HELD);
    held::set_owner_player(w, id, npc);
    let saw = w.resource::<NetIndex>().0[&id];
    let mut item = crate::item::Item::new(HELD, &wood, 1, 0);
    item.held_entity = id.0;
    let mut inv = crate::entity::inventory::PlayerInventory::server_init(&mut w.resource_mut::<crate::entity::NetIds>());
    inv.containers.0[crate::item::moves::BELT].items.push(item);
    w.entity_mut(npc).insert(inv);
    crate::npc::equip::equip_weapon(w, npc);
    let flags = |f: &Fight| f.h.sim.world().get::<held::Held>(saw).unwrap().flags & (ON | BUSY);
    assert_eq!(flags(&f), ON, "ServerNPCStart");

    let w = f.h.sim.world_mut();
    held_port::server_use(w, saw);
    assert!(invoke_lockstep::pending(w, saw, Invoke::ChainsawAttackTick));
    assert_eq!(flags(&f), ON | BUSY, "ServerUse");
    f.wait(1.0);
    assert_eq!(flags(&f), ON | BUSY, "attackSpacing 0.75 + 0.5 s not yet over");
    f.wait(0.5);
    assert_eq!(flags(&f), ON, "DelayedStopAttack");
    f.wait(1.0);
    let w = f.h.sim.world_mut();
    assert_eq!(chainsaw::ammo(w, saw), Some(5), "ReduceAmmo leaves an NPC's");
    assert!(invoke_lockstep::pending(w, saw, Invoke::ChainsawEngineTick), "still repeating");

    chainsaw::set_held(w, saw, false);
    assert!(!invoke_lockstep::pending(w, saw, Invoke::ChainsawEngineTick), "holstered");
    w.insert_resource(InvokeHandler::default());
    chainsaw::server_npc_start(w, saw);
    assert!(invoke_handler::is_invoking(w, saw, chainsaw::ENGINE_TICK), "on lockstep's handler");
}
