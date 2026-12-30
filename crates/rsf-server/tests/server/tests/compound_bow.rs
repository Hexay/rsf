//! The compound bow's held string through the player's commands: `RPC_StringHoldStatus`, the shot's
//! speed limits, the hit's damage, movement and wear (26139947's prefab numbers).

use bevy_ecs::prelude::Entity;
use rsf_physics::v3;

use super::damage_fixture::{Fight, player};
use super::guns_fixture::validate_logs;
use super::harness::B_ID;
use super::weapons::{flown, shoot, strike};
use super::weapons_fixture::*;
use crate::entity::inventory::PlayerInventory;
use crate::entity::player::Player;
use crate::entity::{NetId, NetIndex};
use crate::guns::fired;

const STRING_HOLD_STATUS: u32 = 618_693_016;
const SPINE3: u32 = 1_031_402_764;
const ARROW_SPEED: f32 = 50.0;
/// Half the wooden arrow's, for B to live through a double ([`weaken`]).
const ARROW_DAMAGE: f32 = 25.0;

fn weaken(f: &mut Fight, id: i32) {
    let a = player(&f.h, 1);
    let mut p = shot(f, id).expect("accepted");
    p.ammo.projectile.damage_types[0].1 = ARROW_DAMAGE;
    fired::put(f.h.sim.world_mut(), a, id, p);
}

fn archer(bow: i32) -> (Fight, u64) {
    let mut f = fight(0.0);
    let (item, held) = give_a(&mut f, bow, 1, true);
    give_a(&mut f, ARROW, 10, false);
    let b = player(&f.h, 2);
    f.h.sim.world_mut().get_mut::<Player>(b).unwrap().health = 100.0;
    hold(&mut f, item, 1.2);
    rpc(&mut f, held, crate::weapons::bow::BOW_RELOAD, Vec::new());
    (f, held)
}

fn string(f: &mut Fight, held: u64, on: bool) {
    rpc(f, held, STRING_HOLD_STATUS, vec![u8::from(on)]);
}

fn time(f: &Fight) -> f32 {
    crate::determinism::start::time(f.h.sim.world())
}

/// `secs` in the client's 50 ms ticks, walking `step` m each.
fn ticks(f: &mut Fight, secs: f32, step: f32) {
    for _ in 0..(secs / 0.05).round() as usize {
        f.a_pos.z += step;
        f.wait(0.05);
    }
}

fn shot(f: &Fight, id: i32) -> Option<fired::FiredProjectile> {
    fired::get(f.h.sim.world(), player(&f.h, 1), id)
}

/// Fires arrow 1 at `speed`, hits B's chest with it and gives the damage done.
fn damage_of(f: &mut Fight, held: u64, speed: f32) -> f32 {
    let vel = v3(speed, 0.0, 0.0);
    shoot(f, held, ARROW, 1, vel);
    weaken(f, 1);
    let t = 0.7 / speed;
    let (hit, hv) = flown(f, vel, t, 0.75, 0.005);
    let before = f.b_health();
    strike(f, 1, B_ID, SPINE3, hit, hv, t);
    before - f.b_health()
}

fn condition(f: &Fight) -> f32 {
    let inv = f.h.sim.world().get::<PlayerInventory>(player(&f.h, 1)).unwrap();
    inv.containers.0.iter().flat_map(|c| &c.items).find(|i| i.itemid == COMPOUND).unwrap().condition.unwrap().0
}

fn bow_entity(f: &Fight, held: u64) -> Entity {
    f.h.sim.world().resource::<NetIndex>().0[&NetId(held)]
}

#[test]
fn a_fully_drawn_arrow_flies_twice_as_fast_and_hits_for_double() {
    let (mut f, held) = archer(COMPOUND);
    string(&mut f, held, true);
    ticks(&mut f, 3.1, 0.0);
    let (damage, logs) = validate_logs(|| damage_of(&mut f, held, 2.0 * ARROW_SPEED));
    assert!(!logs.iter().any(|l| l.contains("ProjectileHack")), "{logs:?}");
    assert_eq!(damage, 2.0 * ARROW_DAMAGE);
}

#[test]
fn a_half_drawn_arrow_gets_the_share_of_its_hold() {
    let (mut f, held) = archer(COMPOUND);
    string(&mut f, held, true);
    let drawn = time(&f);
    ticks(&mut f, 1.5, 0.0);
    let vel = v3(1.5 * ARROW_SPEED, 0.0, 0.0);
    shoot(&mut f, held, ARROW, 1, vel);
    let share = (time(&f) - drawn) / 3.0;
    assert!((0.45..0.6).contains(&share), "{share}");
    let m = shot(&f, 1).expect("accepted").modifier;
    assert_eq!((m.damage_scale, m.distance_scale), (1.0 + share, 1.0 + share));
    weaken(&mut f, 1);
    let (hit, hv) = flown(&f, vel, 0.01, 0.75, 0.005);
    strike(&mut f, 1, B_ID, SPINE3, hit, hv, 0.01);
    assert!((100.0 -f.b_health() - ARROW_DAMAGE * (1.0 + share)).abs() < 1e-3, "{}", f.b_health());
}

/// Vanilla's upper speed limit is the full draw's whatever the string does (`getMax: true`), so what an
/// unheld string can't claim is the damage and the range.
#[test]
fn a_hold_that_never_happened_gives_nothing() {
    let (mut f, held) = archer(COMPOUND);
    ticks(&mut f, 3.1, 0.0);
    assert_eq!(damage_of(&mut f, held, 2.0 * ARROW_SPEED), ARROW_DAMAGE);
    let (mut g, held) = archer(COMPOUND);
    string(&mut g, held, true);
    ticks(&mut g, 3.1, 0.0);
    string(&mut g, held, false);
    assert_eq!(damage_of(&mut g, held, ARROW_SPEED), ARROW_DAMAGE, "let go before the shot");
}

#[test]
fn a_string_held_by_another_player_is_not_this_bows() {
    let (mut f, held) = archer(COMPOUND);
    let msg = rsf_net::RpcMessage { entity: held, name_id: STRING_HOLD_STATUS, args: vec![1] };
    f.h.send(2, rsf_net::Payload::encode(&msg).unwrap());
    ticks(&mut f, 3.1, 0.0);
    assert_eq!(damage_of(&mut f, held, ARROW_SPEED), ARROW_DAMAGE);
}

#[test]
fn the_speed_limits_are_the_bows_scales_and_no_other_weapons() {
    let refused = |bow: i32, hold_for: f32, speed: f32| {
        let (mut f, held) = archer(bow);
        if hold_for > 0.0 {
            string(&mut f, held, true);
            ticks(&mut f, hold_for, 0.0);
        }
        let (_, logs) = validate_logs(|| shoot(&mut f, held, ARROW, 1, v3(speed, 0.0, 0.0)));
        let hack = logs.iter().any(|l| l.contains("Velocity (arrow_wooden"));
        assert_eq!(hack, shot(&f, 1).is_none(), "{logs:?}");
        hack
    };
    // (50 ± 0) × scale × (1 ± projectile_forgiveness 0.5)
    assert!(!refused(COMPOUND, 0.0, 149.0));
    assert!(refused(COMPOUND, 0.0, 151.0));
    assert!(!refused(COMPOUND, 0.0, 26.0));
    assert!(refused(COMPOUND, 3.1, 49.0), "too slow for a full draw");
    assert!(!refused(COMPOUND, 3.1, 51.0));
    assert!(refused(BOW, 0.0, 76.0), "the hunting bow keeps its limit");
}

#[test]
fn walking_costs_the_draw_and_standing_wins_it_back() {
    let (mut f, held) = archer(COMPOUND);
    string(&mut f, held, true);
    ticks(&mut f, 3.0, 0.0);
    ticks(&mut f, 0.5, 0.1);
    shoot(&mut f, held, ARROW, 1, v3(ARROW_SPEED, 0.0, 0.0));
    let scale = shot(&f, 1).unwrap().modifier.damage_scale;
    assert!(scale < 1.05, "0.25 s of walking takes the whole bonus: {scale}");
    // The next arrow: a new hold, the penalty gone after 3 s of standing.
    ticks(&mut f, 2.0, 0.0);
    rpc(&mut f, held, crate::weapons::bow::BOW_RELOAD, Vec::new());
    string(&mut f, held, true);
    ticks(&mut f, 3.2, 0.0);
    shoot(&mut f, held, ARROW, 2, v3(2.0 * ARROW_SPEED, 0.0, 0.0));
    assert_eq!(shot(&f, 2).unwrap().modifier.damage_scale, 2.0);
}

#[test]
fn a_shot_ends_the_hold() {
    let (mut f, held) = archer(COMPOUND);
    string(&mut f, held, true);
    ticks(&mut f, 3.1, 0.0);
    shoot(&mut f, held, ARROW, 1, v3(2.0 * ARROW_SPEED, 0.0, 0.0));
    ticks(&mut f, 2.0, 0.0);
    rpc(&mut f, held, crate::weapons::bow::BOW_RELOAD, Vec::new());
    shoot(&mut f, held, ARROW, 2, v3(ARROW_SPEED, 0.0, 0.0));
    assert_eq!(shot(&f, 2).unwrap().modifier.damage_scale, 1.0);
}

#[test]
fn a_string_held_past_three_seconds_wears_the_bow_until_it_is_put_away() {
    let (mut f, held) = archer(COMPOUND);
    string(&mut f, held, true);
    ticks(&mut f, 2.9, 0.0);
    assert_eq!(condition(&f), 100.0);
    ticks(&mut f, 2.1, 0.0);
    // 0.5 a second every 0.5 s: 0.25 each.
    let worn = condition(&f);
    assert!(worn == 99.0 || worn == 98.75, "{worn}");
    let e = bow_entity(&f, held);
    f.a_item = 0;
    ticks(&mut f, 1.0, 0.0);
    let left = condition(&f);
    assert!(f.h.sim.world().get_entity(e).is_ok());
    ticks(&mut f, 2.0, 0.0);
    assert_eq!(condition(&f), left);
}
