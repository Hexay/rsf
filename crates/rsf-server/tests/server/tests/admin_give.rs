//! `inventory.give*` (ConVar.Inventory, `[ServerVar]`): admin-only item spawns with their
//! `note.inv` toast, chat announcement and `ReplyWith` errors.

use super::craft_fixture::{Crafter, PLANNER, WOOD, crafter, lines, replies};
use super::harness::A_ID;
use crate::conn::Connections;
use crate::entity::player::{Player, flags};
use crate::entity::{NetId, NetIndex};
use crate::item::moves::{BELT, MAIN};

pub fn admin() -> Crafter {
    let mut c = crafter();
    let w = c.h.sim.world_mut();
    let conns: Vec<_> = w.resource::<Connections>().0.values().copied().collect();
    for e in conns {
        if let Some(mut conn) = w.get_mut::<crate::conn::Connection>(e) {
            conn.auth_level = 1;
        }
    }
    let p = w.resource::<NetIndex>().0[&NetId(A_ID)];
    w.get_mut::<Player>(p).unwrap().flags |= flags::IS_ADMIN;
    c
}

#[test]
fn a_non_admin_cannot_give_and_gets_no_reply() {
    let mut c = crafter();
    let out = c.console("inventory.give wood 10");
    assert!(lines(&out).is_empty() && replies(&out).is_empty());
    assert_eq!(c.amount(WOOD), 0);
}

#[test]
fn give_spawns_the_stack_toasts_and_announces_it() {
    super::harness::steam_clients();
    let mut c = admin();
    let out = c.console("inventory.give wood 5000");
    assert_eq!(c.amount(WOOD), 5000);
    let l = lines(&out);
    assert_eq!(l[0], format!(r#"note.inv "{WOOD}" "5000""#));
    assert!(l[1].starts_with(r#"chat.add "2" "0" "<color=#eee>SERVER</color> "#), "{l:?}");
    assert!(l[1].contains(" gave themselves 5000 x "), "{l:?}");
}

#[test]
fn give_matches_a_partial_name_and_silent_skips_the_toast() {
    let mut c = admin();
    let out = c.console("inventory.give planner 1 --silent");
    assert_eq!(c.amount(PLANNER), 1);
    assert!(lines(&out).iter().all(|l| !l.starts_with("note.inv")));
}

#[test]
fn giveid_takes_quoted_ids_and_rejects_unknown_ones() {
    let mut c = admin();
    let out = c.console(&format!(r#"inventory.giveid "{WOOD}" "7""#));
    assert_eq!(c.amount(WOOD), 7);
    assert_eq!(lines(&out)[0], format!(r#"note.inv "{WOOD}" "7""#));
    let out = c.console(r#"inventory.giveid "12345" "1""#);
    assert_eq!(replies(&out), ["Invalid Item!"]);
}

/// accept-shop-v2 2934 #15: vanilla's spoil jobs name the uid of the player's n-th give, which has another in ours.
#[test]
fn a_replayed_giveid_takes_over_the_spoil_jobs_of_the_same_give() {
    let mut c = admin();
    let mut pins = crate::gather::pins::SpawnPins::default();
    pins.players = serde_json::from_value(serde_json::json!({
        "given_uids_by_user": {"7": [[WOOD, 900_001], [12345, 0], [WOOD, 900_002], [PLANNER, 900_003]]}
    }))
    .unwrap();
    c.h.sim.world_mut().insert_resource(pins);
    let aliases = |c: &Crafter| c.h.sim.world().resource::<crate::gather::pins::SpawnPins>().clocks.spoil_alias.clone();
    c.console(&format!("inventory.giveid {WOOD} 7"));
    let uid = c.inventory().containers.0[MAIN].items.iter().chain(&c.inventory().containers.0[BELT].items).find(|i| i.itemid == WOOD).map(|i| i.uid);
    assert_eq!(aliases(&c).get(&900_001).copied(), uid);
    c.console("inventory.giveid 12345 1");
    c.console(&format!("inventory.giveid {PLANNER} 1"));
    assert_eq!(aliases(&c).len(), 1, "vanilla's third give was another item");
    c.console(&format!("inventory.giveid {PLANNER} 1"));
    assert!(aliases(&c).contains_key(&900_003));
}

#[test]
fn clearinventory_empties_the_named_containers_or_all() {
    let mut c = admin();
    for part in [MAIN, BELT] {
        c.give(WOOD, 5, part);
    }
    let out = c.console("inventory.clearinventory --belt");
    assert_eq!(c.amount(WOOD), 5);
    assert!(replies(&out)[0].ends_with("'s belt\n"), "{:?}", replies(&out));
    let out = c.console("inventory.clearinventory");
    assert_eq!(c.amount(WOOD), 0);
    assert!(replies(&out)[0].ends_with("'s whole inventory cleared\n"));
    assert_eq!(replies(&c.console("inventory.clearinventory nobody")), ["Could not find player 'nobody'"]);
}

#[test]
fn giveto_finds_the_player_by_name_prefix_or_reports_none() {
    let mut c = admin();
    let out = c.console("inventory.giveto nobody wood 3");
    assert_eq!(replies(&out), ["Couldn't find player!"]);
    let name = {
        let w = c.h.sim.world();
        let p = w.resource::<NetIndex>().0[&NetId(A_ID)];
        w.get::<Player>(p).unwrap().name.clone()
    };
    let prefix: String = name.chars().take(2).collect();
    c.console(&format!("inventory.giveto {prefix} wood 3"));
    assert_eq!(c.amount(WOOD), 3);
}
