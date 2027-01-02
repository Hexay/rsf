//! Scientists (`ScientistNPC2`) going after a weakened player who slipped out of their sight.

use bevy_ecs::prelude::*;

use super::metabolism_fixture::{give, set_health};
use super::npc_sci2_fight::{PLAIN, arena};
use super::npc_targets::{Arena, FRAME};
use super::npc_throw::{AT, ground};
use crate::combat::damage::BULLET;
use crate::combat::hurt_call::hurt_amount;
use crate::combat::state::CombatState;
use crate::entity::Transform;
use crate::entity::antihack::teleport;
use crate::math::Vec3;

pub(super) const AK47: i32 = 1_545_779_598;
/// Where the player is last seen, ahead of the guard.
const SEEN: f32 = 25.0;

fn flat_distance(w: &World, npc: Entity, to: Vec3) -> f32 {
    let p = w.get::<Transform>(npc).unwrap().position;
    (p.x - to.x).hypot(p.z - to.z)
}

/// A guard shoots a player of that health, who vanishes into the ground (a guard knows for a second more where a lost
/// target is). Allies stand `behind` the guard, each hit once by the player but without a shot of its own. The guard
/// and its allies, and where the player was.
pub(super) fn lose<const N: usize>(a: &mut Arena, health: f32, behind: [f32; N]) -> (Entity, [Entity; N], Vec3) {
    give(&mut a.h, 1, AK47, 1);
    let guard = a.put(PLAIN, 0.0);
    let w = a.h.sim.world_mut();
    let id = w.resource::<crate::truth::Prefabs>().id_of(&format!("assets/rust.ai/agents/npcplayer/humannpc/{PLAIN}")).unwrap();
    let allies = behind.map(|d| {
        let at = ground(w, AT.0, AT.1 - d);
        crate::entity::spawn::create_entity(w, id, at, Vec3 { x: 0.0, y: 180.0, z: 0.0 }).unwrap()
    });
    for _ in 0..30 {
        a.h.advance(FRAME);
    }
    let seen = ground(a.h.sim.world(), AT.0, AT.1 + SEEN);
    teleport(a.h.sim.world_mut(), a.awake, seen);
    let hit = (0..600).find(|_| {
        set_health(&mut a.h, a.awake, health);
        a.h.advance(FRAME);
        a.h.sim.world().get::<CombatState>(a.awake).and_then(|s| s.last_attacker) == Some(guard)
    });
    assert!(hit.is_some(), "the guard never hit the player");
    for ally in allies {
        hurt_amount(a.h.sim.world_mut(), ally, 1.0, BULLET, Some(a.awake), false);
    }
    for _ in 0..10 {
        set_health(&mut a.h, a.awake, health);
        a.h.advance(FRAME);
    }
    teleport(a.h.sim.world_mut(), a.awake, Vec3 { y: seen.y - 3.0, ..seen });
    (guard, allies, seen)
}

/// How near the guard and its ally come to where the player was within 12 s.
fn nearest(a: &mut Arena, health: f32) -> [f32; 2] {
    let (guard, [ally], seen) = lose(a, health, [12.0]);
    let mut near = [f32::MAX; 2];
    for _ in 0..360 {
        a.h.advance(FRAME);
        let w = a.h.sim.world();
        near = [(guard, near[0]), (ally, near[1])].map(|(e, d)| d.min(flat_distance(w, e, seen)));
    }
    assert_ne!(a.h.sim.world().get::<CombatState>(a.awake).and_then(|s| s.last_attacker), Some(ally), "the ally shot too");
    for e in [guard, ally] {
        crate::entity::kill::kill(a.h.sim.world_mut(), e);
    }
    near
}

#[test]
#[ignore = "needs out/m2-26139947-2000, out/truth/26139947, out/physics/26139947 and libRustNative.so"]
fn a_guard_rushes_a_weakened_player_out_of_sight_and_brings_an_ally() {
    let weak = nearest(&mut arena(), 40.0);
    let healthy = nearest(&mut arena(), 100.0);
    println!("metres from the last seen spot, guard and ally: weakened {weak:?}, healthy {healthy:?}");
    assert!(weak[0] < 3.0, "the guard: {weak:?}");
    assert!(weak[1] < 3.0, "its ally: {weak:?}");
    assert!(healthy.iter().all(|&d| d > 8.0), "after an armed, healthy player: {healthy:?}");
}
