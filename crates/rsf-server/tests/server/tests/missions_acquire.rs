//! `ItemContainer.Insert` raises onItemAddedRemoved, so an acquire objective ends inside the insert: what the mission
//! sends goes out before what the caller sends about the item. The mission here is the fisherman's second objective alone.

use rsf_net::Packet;
use serde_json::json;

use super::car_lift_car::spawn;
use super::missions_fixture::*;
use super::pickup_timer::drop_visible;
use crate::conn::{Connection, Connections};
use crate::entity::inventory::{PlayerInventory, UPDATED_ITEM_CONTAINER};
use crate::entity::player::{Player, flags};
use crate::entity::rpc_inventory::MOVE_ITEM;
use crate::entity::{Networkable, Transform};
use crate::gather::give::{GiveReason, create, give_item};
use crate::item::moves::MAIN;
use crate::loot::LootInventory;
use crate::loot::panel::RPC_OPEN_LOOT;
use crate::math::Vec3;
use crate::truth::blueprints::{Blueprint, Blueprints};

fn acquiring() -> Option<Talk> {
    let mut content = content_with(|m| {
        for list in ["objectives", "$objectives"] {
            m[list] = json!([m[list][1].clone()]);
        }
        m["objectives"][0]["startAfterCompletedObjectives"] = json!([]);
        m["spawnMissionEntityDefinitions"] = json!([]);
        m["defaultRewardChoices"] = json!([]);
    })?;
    let bp = Blueprint { itemid: TACKLE_ITEM, ingredients: vec![(PRIZE, 1.0)], user_craftable: true, time: 1.0, amount_to_create: 1, ..Default::default() };
    content.truth.blueprints = Blueprints::new([bp], &[TACKLE_ITEM]);
    let mut t = Talk::on(content, |_| {});
    t.accept();
    t.think();
    assert_eq!(t.done(), [false]);
    Some(t)
}

/// The mission's end came before the first packet `about` the item.
fn ended_before(ps: &[Packet], about: impl Fn(&Packet) -> bool) {
    let end = ps.iter().position(|p| matches!(p, Packet::RpcMessage(r) if r.name_id == COMPLETE)).expect("completed");
    let item = ps.iter().position(about).expect("the item's own packet");
    assert!(end < item, "completed at {end}, the item at {item}");
}

fn note(p: &Packet) -> bool {
    matches!(p, Packet::ConsoleCommandS2C(c) if c.0.starts_with(&format!(r#"note.inv "{TACKLE_ITEM}""#)))
}

#[test]
fn a_pickup_ends_the_mission_before_its_note() {
    let Some(mut t) = acquiring() else { return };
    let w = t.h.sim.world_mut();
    let at = w.get::<Transform>(t.me).unwrap().position;
    let tackle = create(w, TACKLE_ITEM, 1).unwrap();
    let id = drop_visible(w, tackle, Vec3::new(at.x, at.y + 0.5, at.z - 1.0));
    let e = w.resource::<crate::entity::NetIndex>().0[&crate::entity::NetId(id)];
    ended_before(&t.rpc_on(e, crate::loot::pickup::PICKUP, &[]), note);
}

#[test]
fn an_admins_give_ends_the_mission_before_its_note() {
    let Some(mut t) = acquiring() else { return };
    let w = t.h.sim.world_mut();
    let conns: Vec<_> = w.resource::<Connections>().0.values().copied().collect();
    for e in conns {
        w.get_mut::<Connection>(e).unwrap().auth_level = 1;
    }
    w.get_mut::<Player>(t.me).unwrap().flags |= flags::IS_ADMIN;
    ended_before(&t.console(&format!(r#"inventory.giveid "{TACKLE_ITEM}" "1""#)), note);
}

#[test]
fn a_craft_ends_the_mission_between_its_done_and_its_note() {
    let Some(mut t) = acquiring() else { return };
    let w = t.h.sim.world_mut();
    let prize = create(w, PRIZE, 1).unwrap();
    give_item(w, t.me, prize, GiveReason::Generic);
    let mut out = t.console(&super::craft_fixture::add(TACKLE_ITEM, 1));
    for _ in 0..40 {
        out.extend(super::harness::packets(&t.h.advance(std::time::Duration::from_millis(50)), 1));
    }
    ended_before(&out, note);
    let done = out.iter().position(|p| matches!(p, Packet::ConsoleCommandS2C(c) if c.0.starts_with("note.craft_done")));
    let end = out.iter().position(|p| matches!(p, Packet::RpcMessage(r) if r.name_id == COMPLETE));
    assert!(done.is_some() && done < end, "{done:?} {end:?}");
}

#[test]
fn looting_ends_the_mission_before_the_containers_update() {
    let Some(mut t) = acquiring() else { return };
    let w = t.h.sim.world_mut();
    let at = w.get::<Transform>(t.me).unwrap().position;
    let e = spawn(w, BOX, Vec3::new(at.x, at.y, at.z - 1.0), None);
    let id = w.get::<Networkable>(e).unwrap().id.0;
    if w.get::<LootInventory>(e).unwrap().0.items.is_empty() {
        let tackle = create(w, TACKLE_ITEM, 1).unwrap();
        w.get_mut::<LootInventory>(e).unwrap().0.insert(tackle).unwrap();
    }
    let uid = w.get::<LootInventory>(e).unwrap().0.items[0].uid;
    let main = w.get::<PlayerInventory>(t.me).unwrap().containers.0[MAIN].uid;
    w.get_mut::<Player>(t.me).unwrap().missions.accepted[0].spawned_mission_entities = vec![("tackle".into(), id)];
    t.rpc_on(e, RPC_OPEN_LOOT, &[]);
    let mut args = [uid.to_le_bytes(), main.to_le_bytes()].concat();
    args.push(0xff);
    args.extend(1u32.to_le_bytes());
    args.extend(0i32.to_le_bytes());
    let out = t.rpc_on(t.me, MOVE_ITEM, &args);
    ended_before(&out, |p| matches!(p, Packet::RpcMessage(r) if r.name_id == UPDATED_ITEM_CONTAINER));
}
