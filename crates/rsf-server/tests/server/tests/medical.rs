//! Medical items on the damage harness: the bandage's `UseSelf` (26139947 effects: bleeding −50,
//! health +5, poison −2; repeatDelay 3), the large medkit's heal over time, and a medical syringe
//! reviving a crawling player through `UseOther`.

use std::time::Duration;

use super::damage_fixture::{Fight, player};
use super::harness::B_ID;
use super::metabolism_fixture::*;
use crate::combat::wounded::{INCAPACITATED, WOUNDED, become_wounded, wounding_tick};
use crate::entity::inventory::PlayerInventory;
use crate::entity::player::Player;
use crate::metabolism::medical::{USE_OTHER, USE_SELF};

/// Gives A `n` × `itemid`, holds it past its deploy delay; (item uid, held entity id).
fn hold(f: &mut Fight, itemid: i32, n: i32) -> (u64, u64) {
    let (uid, held) = give(&mut f.h, 1, itemid, n);
    hold_a(f, uid);
    f.h.advance(Duration::from_secs(3));
    hold_a(f, uid);
    (uid, held)
}

fn amount(f: &Fight, uid: u64) -> Option<i32> {
    let w = f.h.sim.world();
    let inv = w.get::<PlayerInventory>(player(&f.h, 1)).unwrap();
    inv.containers.item(uid).map(|i| i.amount)
}

#[test]
fn a_bandage_stops_bleeding_heals_five_and_is_used_up() {
    let mut f = fight();
    let a = player(&f.h, 1);
    let (uid, held) = hold(&mut f, BANDAGE, 1);
    set_health(&mut f.h, a, 50.0);
    edit(&mut f.h, a, |m| {
        m.bleeding.value = 10.0;
        m.poison.value = 1.0;
    });
    let out = f.h.send(1, rpc(held, USE_SELF, Vec::new()));
    let m = metabolism(&f.h, a);
    assert_eq!((m.bleeding.value, m.poison.value), (0.0, 0.0));
    assert_eq!(health(&f.h, a), 55.0);
    let ids = rpc_ids(&out, 1);
    assert!(ids.contains(&RESET) && ids.contains(&PRE_DESTROY), "{ids:?}");
    assert_eq!(amount(&f, uid), None, "the last bandage is used up");
}

#[test]
fn a_second_bandage_waits_out_the_repeat_delay() {
    let mut f = fight();
    let a = player(&f.h, 1);
    let (uid, held) = hold(&mut f, BANDAGE, 2);
    set_health(&mut f.h, a, 40.0);
    f.h.send(1, rpc(held, USE_SELF, Vec::new()));
    assert_eq!((health(&f.h, a), amount(&f, uid)), (45.0, Some(1)));
    f.h.send(1, rpc(held, USE_SELF, Vec::new()));
    assert_eq!(health(&f.h, a), 45.0, "VerifyClientAttack: attack cooldown");
    f.h.advance(Duration::from_secs(3));
    hold_a(&mut f, uid);
    f.h.send(1, rpc(held, USE_SELF, Vec::new()));
    assert_eq!((health(&f.h, a), amount(&f, uid)), (50.0, None));
}

#[test]
fn a_large_medkit_heals_ten_then_a_hit_point_a_second_of_pending_health() {
    let mut f = fight();
    let a = player(&f.h, 1);
    let (uid, _) = give(&mut f.h, 1, MEDKIT, 1);
    set_health(&mut f.h, a, 30.0);
    let mut args = uid.to_le_bytes().to_vec();
    args.extend(7u32.to_le_bytes());
    args.extend(b"consume");
    f.h.send(1, rpc(super::harness::A_ID, crate::entity::rpc_inventory::ITEM_CMD, args));
    assert_eq!(health(&f.h, a), 40.0);
    edit(&mut f.h, a, |m| {
        m.since_tick = 1.0;    });
    f.h.advance(PERIOD);
    let m = metabolism(&f.h, a);
    // pending_health heals min(1 × delta, pending) and loses as much.
    assert!((m.pending_health.value - (100.0 - 1.0625)).abs() < 1e-4, "{:?}", m.pending_health);
    assert!(health(&f.h, a) >= 40.0 + 1.0625, "{}", health(&f.h, a));
}

#[test]
fn a_syringe_revives_a_crawling_player_and_heals_it() {
    let mut f = fight();
    let b = player(&f.h, 2);
    become_wounded(f.h.sim.world_mut(), b, None);
    assert!(f.h.sim.world().get::<Player>(b).unwrap().has(WOUNDED));
    let (_, held) = hold(&mut f, SYRINGE, 1);
    f.h.send(1, rpc(held, USE_OTHER, B_ID.to_le_bytes().to_vec()));
    let p = f.h.sim.world().get::<Player>(b).unwrap();
    assert!(!p.has(WOUNDED), "StopWounded: someone else's syringe revives");
    // RecoverFromWounded's 2–6, then Health +15; HealthOverTime 20 pending.
    assert!((17.0..21.0).contains(&p.health), "{}", p.health);
    assert_eq!(metabolism(&f.h, b).pending_health.value, 20.0);
}

#[test]
fn a_downed_player_cannot_bandage_itself() {
    let mut f = fight();
    let a = player(&f.h, 1);
    let (uid, held) = hold(&mut f, BANDAGE, 1);
    become_wounded(f.h.sim.world_mut(), a, None);
    let before = health(&f.h, a);
    f.h.send(1, rpc(held, USE_SELF, Vec::new()));
    assert_eq!((health(&f.h, a), amount(&f, uid)), (before, Some(1)));
}

#[test]
fn use_other_reads_its_target_only_once_the_tool_may_be_used() {
    let mut f = fight();
    let (_, held) = hold(&mut f, BANDAGE, 2);
    f.h.send(1, rpc(held, USE_SELF, Vec::new()));
    let out = f.h.send(1, rpc(held, USE_OTHER, vec![1, 2, 3]));
    assert_eq!(super::harness::kicked(&out, 1), None, "VerifyClientAttack refuses first");
}

fn incapacitated(f: &Fight) -> bool {
    let b = player(&f.h, 2);
    (2.0..=6.0).contains(&health(&f.h, b)) && f.h.sim.world().get::<Player>(b).unwrap().has(INCAPACITATED)
}

#[test]
fn a_looted_crawler_collapses() {
    let mut f = fight();
    let b = player(&f.h, 2);
    become_wounded(f.h.sim.world_mut(), b, None);
    assert!(!incapacitated(&f));
    f.h.send(1, rpc(B_ID, crate::persist::sleeper_loot::RPC_LOOT_PLAYER, Vec::new()));
    assert!(incapacitated(&f), "OnStartBeingLooted: GoToIncapacitated");
}

#[test]
fn a_crawler_in_deep_water_collapses_at_its_next_wounding_tick() {
    let mut f = fight();
    let b = player(&f.h, 2);
    let w = f.h.sim.world_mut();
    become_wounded(w, b, None);
    wounding_tick(w, b);
    assert!(!incapacitated(&f), "on land");
    let w = f.h.sim.world_mut();
    w.resource_mut::<crate::world::WorldInfo>().height = crate::world::HeightMap::new(1000, 2, vec![0; 4]).unwrap();
    w.get_mut::<crate::entity::Transform>(b).unwrap().position.y = -5.0;
    wounding_tick(w, b);
    assert!(incapacitated(&f));
}
