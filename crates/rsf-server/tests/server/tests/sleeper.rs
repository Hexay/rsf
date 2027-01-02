//! Sleepers on the harness: a player who leaves stays asleep where they were (the others get its
//! update, not a destroy), comes back into the same entity, can be looted and killed (then the
//! next join is a new player), and persists across a save and load.

use std::time::Duration;

use rsf_net::{Packet, Payload, RpcMessage};
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{BaseCombat, BaseNetworkable, BasePlayer, Entity, PlayerUpdateLoot, UpdateItemContainer};
use rsf_proto::{Limits, Message};

use super::harness::*;
use crate::entity::groups::SubscriberIndex;
use crate::entity::inventory::{PlayerInventory, UPDATED_ITEM_CONTAINER};
use crate::entity::player::{PLAYER_PREFAB, Player, flags, life};
use crate::entity::rpc_inventory::MOVE_ITEM;
use crate::entity::sash::DISPLAY_SASH;
use crate::entity::{NetId, NetIndex};
use crate::gather::pins::SpawnPins;
use crate::item::Ownership;
use crate::net::ConnId;
use crate::persist::sleeper;
use crate::persist::sleeper_loot::RPC_LOOT_PLAYER;
use crate::truth::ItemDefinitions;

fn player(h: &Harness, id: u64) -> Option<bevy_ecs::entity::Entity> {
    h.sim.world().resource::<NetIndex>().0.get(&NetId(id)).copied()
}

fn flags_of(h: &Harness, id: u64) -> i32 {
    let w = h.sim.world();
    w.get::<Player>(player(h, id).unwrap()).unwrap().flags
}

pub(super) fn entities_of(out: &[crate::net::NetCommand], conn: u64, id: u64) -> Vec<rsf_proto::generated::protobuf::Entity> {
    packets(out, conn)
        .into_iter()
        .filter_map(|p| match p {
            Packet::Entities(e) if e.entity.base_networkable.as_ref().is_some_and(|b| b.uid.0 == id) => {
                Some(e.entity)
            }
            _ => None,
        })
        .collect()
}

fn two_players() -> Harness {
    let mut h = Harness::new();
    h.join(1, 11);
    h.join(2, 22_000_000);
    h
}

#[test]
fn a_leaving_player_sleeps_where_it_was_and_the_others_see_it() {
    let mut h = two_players();
    let mut out = h.disconnect(2);
    out.extend(h.advance(NET));
    assert!(
        !packets(&out, 1).iter().any(|p| matches!(p, Packet::EntityDestroy(d) if d.id == B_ID)),
        "no destroy"
    );
    let seen = entities_of(&out, 1, B_ID);
    let f = seen.last().expect("an update of the sleeper").base_player.as_ref().unwrap().player_flags;
    assert!(f & flags::SLEEPING != 0 && f & flags::CONNECTED == 0, "{f:#x}");
    let f = flags_of(&h, B_ID);
    assert!(f & flags::SLEEPING != 0 && f & flags::CONNECTED == 0 && f & flags::SERVER_FALL == 0);
    let w = h.sim.world();
    assert!(!w.resource::<SubscriberIndex>().0.contains_key(&ConnId(2)));
    assert!(w.get::<Player>(player(&h, B_ID).unwrap()).unwrap().owner.is_none());
}

#[test]
fn a_sleeper_whose_ground_went_sends_its_server_fall_flag() {
    let mut h = two_players();
    h.disconnect(2);
    h.advance(NET);
    let e = player(&h, B_ID).unwrap();
    let w = h.sim.world_mut();
    assert!(w.get::<crate::entity::NetworkDirty>(e).is_none(), "at rest");
    crate::entity::player_triggers::delayed_server_fall(w, e);
    assert!(w.get::<crate::entity::NetworkDirty>(e).is_some(), "SetPlayerFlag's SendNetworkUpdate");
    assert!(flags_of(&h, B_ID) & flags::SERVER_FALL != 0);
}

#[test]
fn the_same_user_resumes_its_sleeper_with_its_inventory() {
    let mut h = two_players();
    h.disconnect(2);
    h.advance(NET);
    let out = h.join(3, 22_000_000);
    let e = h.sim.world().resource::<SubscriberIndex>().0[&ConnId(3)];
    assert_eq!(player(&h, B_ID), Some(e), "the sleeper, not a new player");
    let own = entities_of(&out, 3, B_ID);
    let f = own.first().unwrap().base_player.as_ref().unwrap().player_flags;
    assert!(f & flags::SLEEPING != 0 && f & flags::CONNECTED != 0, "{f:#x}");
    let types: Vec<i32> = packets(&out, 3)
        .into_iter()
        .filter_map(|p| match p {
            Packet::RpcMessage(r) if r.name_id == UPDATED_ITEM_CONTAINER && r.entity == B_ID => {
                UpdateItemContainer::decode(&r.args, Limits::NONE).ok().map(|u| u.r#type)
            }
            _ => None,
        })
        .collect();
    assert_eq!(types, vec![0, 1, 2], "PlayerInventory.SendSnapshot");
    let w = h.sim.world();
    let belt = &w.get::<PlayerInventory>(e).unwrap().containers.0[1];
    assert_eq!(belt.items.iter().map(|i| i.uid).collect::<Vec<_>>(), vec![B_ID + 4, B_ID + 6]);
}

#[test]
fn a_sleeper_can_be_looted() {
    let mut h = two_players();
    let at = h.sim.world().get::<crate::entity::Transform>(player(&h, A_ID).unwrap()).unwrap().position;
    h.wake(1, at);
    h.disconnect(2);
    h.advance(Duration::from_millis(1500));
    let loot = RpcMessage { entity: B_ID, name_id: RPC_LOOT_PLAYER, args: Vec::new() };
    let out = h.send(1, loot.encode().unwrap());
    let update = packets(&out, 1)
        .into_iter()
        .find_map(|p| match p {
            Packet::RpcMessage(r) if r.entity == A_ID && !r.args.is_empty() => {
                PlayerUpdateLoot::decode(&r.args, Limits::NONE).ok().filter(|u| u.entity_id.0 == B_ID)
            }
            _ => None,
        })
        .expect("UpdateLoot");
    let uids: Vec<u64> = update.containers.iter().map(|c| c.uid.0).collect();
    assert_eq!(uids, vec![B_ID + 1, B_ID + 3, B_ID + 2], "main, wear, belt");
    let mut args = (B_ID + 4).to_le_bytes().to_vec();
    args.extend((A_ID + 1).to_le_bytes());
    args.push(-1i8 as u8);
    args.extend(0u32.to_le_bytes());
    args.extend(0i32.to_le_bytes());
    let mv = RpcMessage { entity: A_ID, name_id: MOVE_ITEM, args };
    let out = h.send(1, mv.encode().unwrap());
    let held: Vec<&str> = packets(&out, 1)
        .iter()
        .filter_map(|p| match p {
            Packet::EntityDestroy(d) if d.id == B_ID + 5 => Some("destroy"),
            Packet::GroupChange(c) if c.id == B_ID + 5 => Some("group"),
            _ => None,
        })
        .collect();
    assert_eq!(held, ["destroy", "group"], "off the sleeper (Limbo), then onto the looter");
    let w = h.sim.world();
    let a = w.get::<PlayerInventory>(player(&h, A_ID).unwrap()).unwrap();
    let b = w.get::<PlayerInventory>(player(&h, B_ID).unwrap()).unwrap();
    assert!(a.containers.item(B_ID + 4).is_some(), "the sleeper's rock moved to the looter");
    assert!(b.containers.item(B_ID + 4).is_none());
    let held = w.get::<crate::entity::held::Held>(player(&h, B_ID + 5).unwrap()).unwrap();
    assert_eq!(held.owner, Some(NetId(A_ID)));
}

/// `ItemModEntity.OnParentChanged` of a `playerOnlyEntity` item: killed without an owner, created anew for the next.
#[test]
fn a_plan_taken_from_a_sleeper_gets_a_new_held_entity() {
    const PLANNER: i32 = 1_525_520_776;
    let (mut b, _) = super::base_harness::base(1.5, 0.0, 50);
    let mut defs: Vec<_> = b.h.sim.world().resource::<ItemDefinitions>().iter().cloned().collect();
    defs.iter_mut().find(|d| d.itemid == PLANNER).unwrap().player_only_entity = true;
    b.h.sim.world_mut().insert_resource(ItemDefinitions::new(defs));
    let looter = b.player();
    let at = b.h.sim.world().get::<crate::entity::Transform>(looter).unwrap().position;
    let sleeper = super::base_harness::second_player(&mut b, crate::math::Vec3 { x: at.x - 1.0, ..at });
    let (plan, old) = super::metabolism_fixture::give(&mut b.h, 2, PLANNER, 1);
    assert!(player(&b.h, old).is_some(), "the sleeper-to-be holds a plan");
    b.h.disconnect(2);
    b.h.advance(Duration::from_millis(1500));
    let [me, other] = [looter, sleeper].map(|e| crate::deployable::ctx::net_id(b.h.sim.world(), e));
    super::base_harness::rpc(&mut b, other, RPC_LOOT_PLAYER, Vec::new());
    assert_eq!(b.h.sim.world().get::<crate::loot::panel::Looting>(looter).and_then(|l| l.source), Some(sleeper));
    let main = b.h.sim.world().get::<PlayerInventory>(looter).unwrap().containers.0[crate::item::moves::MAIN].uid;
    super::base_harness::move_item(&mut b, 1, plan, main, -1, 0);
    assert!(b.h.sim.world().get::<PlayerInventory>(looter).unwrap().containers.item(plan).is_some(), "taken");
    assert_eq!(player(&b.h, old), None, "the sleeper's is killed");
    let new = b.h.sim.world().get::<PlayerInventory>(looter).unwrap().containers.item(plan).unwrap().held_entity;
    let held = b.h.sim.world().get::<crate::entity::held::Held>(player(&b.h, new).unwrap()).unwrap();
    assert_eq!(held.owner, Some(NetId(me)));
}

#[test]
fn a_part_taken_from_a_sleeper_takes_its_share_of_the_ownership_along() {
    let mut h = two_players();
    let at = h.sim.world().get::<crate::entity::Transform>(player(&h, A_ID).unwrap()).unwrap().position;
    h.wake(1, at);
    h.disconnect(2);
    h.advance(Duration::from_millis(1500));
    let share = |amount| Some(vec![Ownership { username: Some("a".into()), reason: Some("b".into()), amount }]);
    let (looter, sleeper) = (player(&h, A_ID).unwrap(), player(&h, B_ID).unwrap());
    let mut inv = h.sim.world_mut().get_mut::<PlayerInventory>(sleeper).unwrap();
    let (c, i) = inv.containers.find(B_ID + 4).unwrap();
    let item = &mut inv.containers.0[c].items[i];
    (item.amount, item.ownership) = (2, share(2));
    h.send(1, RpcMessage { entity: B_ID, name_id: RPC_LOOT_PLAYER, args: Vec::new() }.encode().unwrap());
    let mut args = (B_ID + 4).to_le_bytes().to_vec();
    args.extend((A_ID + 1).to_le_bytes());
    args.push(5);
    args.extend(1u32.to_le_bytes());
    args.extend(0i32.to_le_bytes());
    h.send(1, RpcMessage { entity: A_ID, name_id: MOVE_ITEM, args }.encode().unwrap());
    let inventory = |e| &h.sim.world().get::<PlayerInventory>(e).unwrap().containers;
    let main = &inventory(looter).0[0];
    let (taken, kept) = (&main.items[main.slot(5).unwrap()], inventory(sleeper).item(B_ID + 4).unwrap());
    assert_eq!([(taken.amount, &taken.ownership), (kept.amount, &kept.ownership)], [(1, &share(1)), (1, &share(1))]);
}

#[test]
fn a_killed_sleeper_leaves_a_corpse_and_its_user_respawns_new() {
    let mut h = two_players();
    h.disconnect(2);
    h.advance(NET);
    let e = player(&h, B_ID).unwrap();
    let w = h.sim.world_mut();
    let mut hit = crate::combat::hit::HitInfo::new_damage(
        None,
        e,
        crate::combat::damage::GENERIC,
        500.0,
        rsf_physics::Vec3::ZERO,
        rsf_physics::Vec3::ZERO,
    );
    crate::combat::player::hurt(w, e, &mut hit);
    assert_eq!(w.get::<Player>(e).unwrap().lifestate, life::DEAD);
    h.advance(NET);
    assert!(player(&h, B_ID).is_none(), "KillMessage");
    h.join(3, 22_000_000);
    let e = h.sim.world().resource::<SubscriberIndex>().0[&ConnId(3)];
    let id = h.sim.world().get::<crate::entity::Networkable>(e).unwrap().id.0;
    assert!(id > B_ID + 7, "a new player: {id}");
}

const BODY_ID: u64 = 90_001;

/// A dead body of user 22,000,000 saved with `saved` flags, loaded from a running server's save (`live`) or a real one.
fn load_body(saved: i32, live: bool) -> Harness {
    let mut h = Harness::new();
    h.join(1, 11);
    let w = h.sim.world_mut();
    w.resource_mut::<SpawnPins>().live_save = live;
    let rec = Entity {
        base_networkable: Some(Box::new(BaseNetworkable { uid: NetworkableId(BODY_ID), group: 0, prefab_id: PLAYER_PREFAB })),
        base_player: Some(Box::new(BasePlayer { userid: 22_000_000, player_flags: saved, ..Default::default() })),
        base_combat: Some(Box::new(BaseCombat { state: life::DEAD, health: 3.25, ..Default::default() })),
        ..Default::default()
    };
    let e = sleeper::spawn(w, &rec);
    sleeper::load(w, e, &rec);
    h
}

/// netvis-reconnect 33109: saved with 0x8004, sent with 0x8000. A sleeper's 0.6 m padding let impact effects through.
#[test]
fn a_running_servers_awake_body_stays_awake() {
    let h = load_body(DISPLAY_SASH, true);
    assert_eq!(flags_of(&h, BODY_ID), DISPLAY_SASH);
    let (w, e) = (h.sim.world(), player(&h, BODY_ID).unwrap());
    assert_eq!(crate::entity::bounds::antihack_padding(w, e), 0.1);
    assert_eq!(crate::entity::sleep_time::seconds_sleeping(w, e), 0.0);
    assert!(w.get::<crate::entity::colliders::EntityColliders>(e).is_none(), "Die's DisablePlayerCollider");
}

#[test]
fn every_other_saved_player_loads_asleep() {
    for (saved, live) in [(DISPLAY_SASH, false), (DISPLAY_SASH | flags::CONNECTED, true), (DISPLAY_SASH | flags::SLEEPING, true)] {
        let h = load_body(saved, live);
        let fall = if live { 0 } else { flags::SERVER_FALL };
        assert_eq!(flags_of(&h, BODY_ID), DISPLAY_SASH | flags::SLEEPING | fall, "saved {saved:#x}, live {live}");
    }
}

/// netvis-reconnect 33109: hit again and again, its containers sent long before the save. A real load marks them dirty.
#[test]
fn a_hit_on_a_running_servers_body_shows_nobody_its_containers_again() {
    for (live, sent) in [(true, vec![]), (false, vec![1, 2])] {
        let mut h = load_body(DISPLAY_SASH, live);
        let body = player(&h, BODY_ID).unwrap();
        // OnAttacked's `inventory.ServerUpdate(0f)`
        crate::entity::inventory::server_update(h.sim.world_mut(), body);
        let out = h.advance(NET);
        let types: Vec<i32> = super::inventory::updates(&out, 1).iter().map(|u| u.r#type).collect();
        assert_eq!(types, sent, "live {live}");
    }
}

/// `FindSleeping` misses it: a new player, and the body stays.
#[test]
fn the_user_of_an_awake_body_joins_as_a_new_player() {
    let mut h = load_body(DISPLAY_SASH, true);
    h.join(2, 22_000_000);
    let own = h.sim.world().resource::<SubscriberIndex>().0[&ConnId(2)];
    let body = player(&h, BODY_ID).expect("the body stays");
    assert_ne!(own, body);
    assert!(h.sim.world().get::<Player>(body).unwrap().owner.is_none());
}

#[test]
fn a_sleeper_persists_through_a_save_and_its_user_resumes_it() {
    let mut h = two_players();
    h.disconnect(2);
    h.advance(NET);
    let before = flags_of(&h, B_ID);
    let b = player(&h, B_ID).unwrap();
    crate::metabolism::get_mut(h.sim.world_mut(), b).calories.value = 123.0;
    let content = crate::sim::Content {
        truth: crate::testing::synthetic_truth(),
        ..Default::default()
    };
    let mut h2 = super::persist::restart(h.sim.world(), content);
    assert_eq!(flags_of(&h2, B_ID), before);
    let e = player(&h2, B_ID).unwrap();
    let w = h2.sim.world();
    assert_eq!(w.get::<Player>(e).unwrap().userid, 22_000_000);
    let m = w.get::<crate::metabolism::Metabolism>(e).unwrap();
    assert_eq!(m.calories.value, 123.0, "PlayerMetabolism.Load");
    assert!(w.get::<crate::entity::Transform>(e).is_some());
    // Player A was connected at the save: a sleeper too, after the restart.
    assert!(flags_of(&h2, A_ID) & flags::SLEEPING != 0);
    h2.join(5, 22_000_000);
    assert_eq!(
        h2.sim.world().resource::<SubscriberIndex>().0.get(&ConnId(5)),
        Some(&e)
    );
}
