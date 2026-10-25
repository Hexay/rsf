//! Sleepers on the harness: a player who leaves stays asleep where they were (the others get its
//! update, not a destroy), comes back into the same entity, can be looted and killed (then the
//! next join is a new player), and persists across a save and load.

use std::time::Duration;

use rsf_net::{Packet, Payload, RpcMessage};
use rsf_proto::generated::protobuf::{PlayerUpdateLoot, UpdateItemContainer};
use rsf_proto::{Limits, Message};

use super::harness::*;
use crate::entity::groups::SubscriberIndex;
use crate::entity::inventory::{PlayerInventory, UPDATED_ITEM_CONTAINER};
use crate::entity::player::{Player, flags, life};
use crate::entity::rpc_inventory::MOVE_ITEM;
use crate::entity::{NetId, NetIndex};
use crate::net::ConnId;
use crate::persist::sleeper_loot::RPC_LOOT_PLAYER;

fn player(h: &Harness, id: u64) -> Option<bevy_ecs::entity::Entity> {
    h.sim.world().resource::<NetIndex>().0.get(&NetId(id)).copied()
}

fn flags_of(h: &Harness, id: u64) -> i32 {
    let w = h.sim.world();
    w.get::<Player>(player(h, id).unwrap()).unwrap().flags
}

fn entities_of(out: &[crate::net::NetCommand], conn: u64, id: u64) -> Vec<rsf_proto::generated::protobuf::Entity> {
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
    h.send(1, mv.encode().unwrap());
    let w = h.sim.world();
    let a = w.get::<PlayerInventory>(player(&h, A_ID).unwrap()).unwrap();
    let b = w.get::<PlayerInventory>(player(&h, B_ID).unwrap()).unwrap();
    assert!(a.containers.item(B_ID + 4).is_some(), "the sleeper's rock moved to the looter");
    assert!(b.containers.item(B_ID + 4).is_none());
    let held = w.get::<crate::entity::held::Held>(player(&h, B_ID + 5).unwrap()).unwrap();
    assert_eq!(held.owner, Some(NetId(A_ID)));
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
