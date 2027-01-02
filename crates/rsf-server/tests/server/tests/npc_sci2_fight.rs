//! Whom live oil rig scientists (`ScientistNPC2`) fight, driven from outside as `npc_targets` does: a guard, a victim and
//! the damage done.

use bevy_ecs::prelude::*;

use super::npc_targets::{Arena, FRAME, Victim};
use super::npc_throw::ground;
use crate::combat::state::CombatState;
use crate::entity::antihack::teleport;
use crate::entity::{Networkable, Transform};

const GUARDS: [&str; 3] = [PLAIN, "scientist/gen2/scientist2.shotgun.prefab", "scientist/gen2/scientist2.heavy.prefab"];
pub(super) const PLAIN: &str = "scientist/gen2/scientist2.prefab";

/// `RUST_LOG=rsf_server::npc=debug` shows the guards' states.
pub(super) fn arena() -> Arena {
    let log = std::env::var("RUST_LOG").unwrap_or_else(|_| "warn".into());
    let _ = tracing_subscriber::fmt().with_env_filter(log).with_ansi(false).with_test_writer().try_init();
    Arena::new()
}

fn guard(w: &mut World) -> Entity {
    let prefabs = w.resource::<crate::truth::Prefabs>();
    let id = prefabs.id_of(&format!("assets/rust.ai/agents/npcplayer/humannpc/{PLAIN}")).unwrap();
    w.query::<(Entity, &Networkable)>().iter(w).find(|(_, n)| n.prefab_id == id).unwrap().0
}

/// What a guard's hit left a player of 100 health in a vanilla fight.
const VANILLA_LEFT: f32 = 92.6875;

/// The angle between where `npc` faces and where `to` stands, in degrees.
pub(super) fn off(w: &World, npc: Entity, to: Entity) -> f32 {
    let (n, t) = (w.get::<Transform>(npc).unwrap(), w.get::<Transform>(to).unwrap().position);
    let bearing = (t.x - n.position.x).atan2(t.z - n.position.z).to_degrees();
    ((n.rotation.y - bearing + 540.0).rem_euclid(360.0) - 180.0).abs()
}

#[test]
#[ignore = "needs out/m2-26139947-2000, out/truth/26139947, out/physics/26139947 and libRustNative.so"]
fn every_oil_rig_guard_shoots_a_player_who_steps_into_view() {
    let mut a = arena();
    let done = GUARDS.map(|path| {
        let npc = a.put(path, 0.0);
        // State_Patrol's enter forgets whom the guard saw before it
        for _ in 0..30 {
            a.h.advance(FRAME);
        }
        let w = a.h.sim.world_mut();
        let t = w.get::<Transform>(npc).unwrap();
        let (sin, cos) = t.rotation.y.to_radians().sin_cos();
        let ahead = ground(w, t.position.x + 6.0 * sin, t.position.z + 6.0 * cos);
        teleport(w, a.awake, ahead);
        let (mut done, mut first) = (0.0, None);
        for _ in 0..240 {
            a.heal_players();
            a.h.advance(FRAME);
            let w = a.h.sim.world();
            if w.get::<CombatState>(a.awake).and_then(|s| s.last_attacker) == Some(npc) {
                let left = crate::combat::state::health(w, a.awake);
                done += 100.0 - left;
                first.get_or_insert(left);
            }
        }
        assert_eq!(first, Some(VANILLA_LEFT), "{path}: a player's health after the first hit");
        let w = a.h.sim.world_mut();
        crate::entity::kill::kill(w, npc);
        teleport(w, a.awake, a.far);
        done
    });
    println!("damage by guard: {done:?}");
    assert!(done.iter().all(|&d| d > 0.0), "plain, shotgun, heavy: {done:?}");
}

#[test]
#[ignore = "needs out/m2-26139947-2000, out/truth/26139947, out/physics/26139947 and libRustNative.so"]
fn guards_leave_each_other_alone() {
    let fought = arena().wrong(&GUARDS, &[Victim::Npc(PLAIN)], false);
    assert!(fought.is_empty(), "attacked: {fought:?}");
}

/// NPCTeam_Scientist attacks players and its `attackers`, no other team. Its bullets go through an animal
/// (`BaseProjectile.ServerUse`).
#[test]
#[ignore = "needs out/m2-26139947-2000, out/truth/26139947, out/physics/26139947 and libRustNative.so"]
fn a_guard_leaves_a_bear_alone_until_it_hurts_it() {
    const BEAR: Victim = Victim::Npc("assets/rust.ai/agents/bear/bear.prefab");
    let mut combat = Vec::new();
    let done = arena().damage(PLAIN, BEAR, 12.0, 8.0, |w, bear| {
        let npc = guard(w);
        combat.push(crate::base::flags::has(w, npc, crate::base::flags::RESERVED3));
        if combat.len() == 120 {
            crate::combat::hurt_call::hurt_amount(w, npc, 1.0, crate::combat::damage::BITE, Some(bear), false);
        }
    });
    assert!(!combat[..120].contains(&true), "left alone");
    assert!(combat[120..].contains(&true), "fights back");
    assert_eq!(done, 0.0);
}

/// Hit once from 20 m behind, by a player it hasn't noticed.
#[test]
#[ignore = "needs out/m2-26139947-2000, out/truth/26139947, out/physics/26139947 and libRustNative.so"]
fn a_guard_turns_and_returns_a_hit_from_behind() {
    let mut a = arena();
    let mut angles = Vec::new();
    let done = a.damage(PLAIN, Victim::Awake, -20.0, 10.0, |w, e| {
        let npc = guard(w);
        angles.push(off(w, npc, e));
        if angles.len() == 5 {
            crate::combat::hurt_call::hurt_amount(w, npc, 1.0, crate::combat::damage::BULLET, Some(e), false);
        }
    });
    println!("degrees off, every second: {:?}", angles.iter().step_by(30).collect::<Vec<_>>());
    assert!(angles[4] > 90.0, "it looks elsewhere when hit");
    assert!(angles[90..].iter().any(|&d| d < 5.0), "never turned");
    assert!(done > 0.0, "never hit back");
}

/// A guard hit from 20 m behind: the degrees it turned in each later frame, and the frame of its first hit.
fn surprise(a: &mut Arena, path: &str) -> (Vec<f32>, Option<usize>) {
    let npc = a.put(path, 0.0);
    for _ in 0..30 {
        a.h.advance(FRAME);
    }
    let w = a.h.sim.world_mut();
    let t = w.get::<Transform>(npc).unwrap();
    let (sin, cos) = t.rotation.y.to_radians().sin_cos();
    let behind = ground(w, t.position.x - 20.0 * sin, t.position.z - 20.0 * cos);
    teleport(w, a.awake, behind);
    crate::combat::hurt_call::hurt_amount(w, npc, 1.0, crate::combat::damage::BULLET, Some(a.awake), false);
    let (mut turned, mut hit) = (Vec::new(), None);
    let mut before = off(a.h.sim.world(), npc, a.awake);
    for i in 0..600 {
        a.heal_players();
        a.h.advance(FRAME);
        let w = a.h.sim.world();
        let now = off(w, npc, a.awake);
        turned.push(before - now);
        before = now;
        if hit.is_none() && w.get::<CombatState>(a.awake).and_then(|s| s.last_attacker) == Some(npc) {
            hit = Some(i);
        }
    }
    let w = a.h.sim.world_mut();
    crate::entity::kill::kill(w, npc);
    teleport(w, a.awake, a.far);
    (turned, hit)
}

/// `State_ScientistSurprised`: no shot for its first 0.6 s, and a heavy waits 0.5 s before it turns, slowly.
#[test]
#[ignore = "needs out/m2-26139947-2000, out/truth/26139947, out/physics/26139947 and libRustNative.so"]
fn a_surprised_guard_turns_before_it_shoots() {
    let mut a = arena();
    for (path, rate) in [(GUARDS[0], 120.0), (GUARDS[2], 45.0)] {
        let (turned, hit) = surprise(&mut a, path);
        // the hit may find it in the middle of a patrol turn
        let still = turned.iter().position(|&d| d.abs() <= 0.5).expect("never still");
        let start = still + turned[still..].iter().position(|&d| d > 0.5).expect("never turned");
        let rates: Vec<f32> = turned[start..].iter().map(|d| (d / FRAME.as_secs_f32()).round()).collect();
        println!("{path}: turns from frame {start} at {:?} degrees/s, first hit {hit:?}", &rates[..40]);
        assert!(rates[1..8].iter().all(|r| (r - rate).abs() <= 1.0), "{path}: {:?}", &rates[..8]);
        assert!(hit.is_some_and(|h| h as f32 * FRAME.as_secs_f32() >= 0.6), "{path}: first hit in frame {hit:?}");
    }
}

#[test]
#[ignore = "needs out/m2-26139947-2000, out/truth/26139947, out/physics/26139947 and libRustNative.so"]
fn a_guard_sees_no_further_than_its_long_range_rectangle() {
    // gen2.json LongRangeVisionRectangle.z is 60
    assert_eq!(arena().damage(PLAIN, Victim::Awake, 80.0, 6.0, |_, _| {}), 0.0);
}
