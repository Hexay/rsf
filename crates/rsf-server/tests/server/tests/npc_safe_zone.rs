//! Live NPCs and players hurting each other in a safe zone.

use bevy_ecs::prelude::*;

use super::npc_sci2_fight::{PLAIN, arena};
use super::npc_targets::{Arena, FRAME, ROAM};
use super::npc_throw::{AT, ground};
use super::scheduled_death_effects::sphere_zone;
use crate::combat::damage::BULLET;
use crate::combat::hit::HitInfo;
use crate::combat::state::{CombatState, health, mark_hostile_for_player};
use crate::entity::antihack::teleport;
use crate::world::safe_zones::SafeZones;

/// (frames after `by`'s first hit on the player, the damage it did) in 6 s.
fn attacked(a: &mut Arena, by: Entity) -> (usize, f32) {
    let (mut frames, mut done) = (0, 0.0);
    for _ in 0..180 {
        a.heal_players();
        a.h.advance(FRAME);
        let w = a.h.sim.world();
        if w.get::<CombatState>(a.awake).and_then(|s| s.last_attacker) == Some(by) {
            frames += 1;
            done += 100.0 - health(w, a.awake);
        }
    }
    (frames, done)
}

#[test]
#[ignore = "needs out/m2-26139947-2000, out/truth/26139947, out/physics/26139947 and libRustNative.so"]
fn scientists_hurt_only_hostile_players_in_a_safe_zone() {
    for path in [PLAIN, ROAM] {
        // an arena each: wounds of the first would bleed on in the second
        let mut a = arena();
        let at = ground(a.h.sim.world(), AT.0, AT.1);
        a.h.sim.world_mut().insert_resource(sphere_zone(at, 30.0));
        let npc = a.put(path, 0.0);
        // a guard forgets whom it saw before its first patrol
        for _ in 0..30 {
            a.h.advance(FRAME);
        }
        let w = a.h.sim.world_mut();
        let ahead = ground(w, AT.0, AT.1 + 6.0);
        teleport(w, a.awake, ahead);
        let (hit, peaceful) = attacked(&mut a, npc);
        mark_hostile_for_player(a.h.sim.world_mut(), a.awake, 7.0);
        let (_, hostile) = attacked(&mut a, npc);
        println!("heard: {path}: {hit} frames after a harmless hit ({peaceful}), then {hostile} damage");
        assert!(hit > 0 && peaceful == 0.0 && hostile > 0.0, "{path}");
    }
}

/// A player's shot at a scientist 6 m from it.
fn shot(a: &mut Arena) -> f32 {
    let npc = a.put(ROAM, 0.0);
    let w = a.h.sim.world_mut();
    let from = ground(w, AT.0, AT.1 - 6.0);
    teleport(w, a.awake, from);
    for _ in 0..10 {
        a.heal_players();
        a.h.advance(FRAME);
    }
    let w = a.h.sim.world_mut();
    let before = health(w, npc);
    let at = crate::entity::bounds::position(w, npc).unwrap();
    let mut hit = HitInfo::new_damage(Some(a.awake), npc, BULLET, 20.0, at, at);
    crate::melee::on_attacked(w, npc, &mut hit);
    let done = before - health(w, npc);
    crate::entity::kill::kill(w, npc);
    teleport(w, a.awake, a.far);
    a.h.advance(FRAME);
    done
}

#[test]
#[ignore = "needs out/m2-26139947-2000, out/truth/26139947, out/physics/26139947 and libRustNative.so"]
fn a_player_hurts_no_scientist_in_or_from_a_safe_zone() {
    let mut a = arena();
    assert!(shot(&mut a) > 0.0);
    // the scientist's place, then the player's
    for dz in [3.0, -9.0] {
        let at = ground(a.h.sim.world(), AT.0, AT.1 + dz);
        a.h.sim.world_mut().insert_resource(sphere_zone(at, 5.0));
        assert_eq!(shot(&mut a), 0.0, "zone {dz} m ahead");
    }
    a.h.sim.world_mut().insert_resource(SafeZones::default());
    assert!(shot(&mut a) > 0.0);
}
