//! Scientists (`ScientistNPC2`) hearing a player they don't see.

use bevy_ecs::prelude::*;

use super::metabolism_fixture::give;
use super::npc_sci2_fight::{PLAIN, arena, off};
use super::npc_sci2_rush::{AK47, lose};
use super::npc_targets::{Arena, FRAME};
use super::npc_throw::ground;
use crate::base::flags;
use crate::entity::antihack::teleport;
use crate::entity::{NetId, NetIndex, Transform};
use crate::math::Vec3;

/// The player's rifle goes off where the player stands.
fn shot(a: &mut Arena) {
    let (_, held) = give(&mut a.h, 1, AK47, 1);
    let w = a.h.sim.world_mut();
    let gun = w.resource::<NetIndex>().0[&NetId(held)];
    crate::animal::brain::noise::weapon_shot(w, a.awake, Some(gun));
}

/// The guard sneaks about for a player it lost; a shot 30 m to the side, from out of sight, and it runs there.
#[test]
#[ignore = "needs out/m2-26139947-2000, out/truth/26139947, out/physics/26139947 and libRustNative.so"]
fn a_shot_ends_a_search() {
    let a = &mut arena();
    let (guard, [], seen) = lose(a, 40.0, []);
    let place = |w: &World| w.get::<Transform>(guard).unwrap().position;
    let mut sneaked = 0.0;
    let searching = (0..1800).find(|_| {
        let before = place(a.h.sim.world());
        a.h.advance(FRAME);
        let w = a.h.sim.world();
        if flags::has(w, guard, flags::RESERVED5) {
            sneaked += (place(w).x - before.x).hypot(place(w).z - before.z);
        }
        sneaked > 5.0
    });
    assert!(searching.is_some(), "the guard never searched");
    let from = ground(a.h.sim.world(), seen.x + 30.0, seen.z);
    teleport(a.h.sim.world_mut(), a.awake, Vec3 { y: from.y - 3.0, ..from });
    shot(a);
    let (mut ran, mut nearest) = (0.0_f32, f32::MAX);
    for _ in 0..240 {
        let before = place(a.h.sim.world());
        a.h.advance(FRAME);
        let w = a.h.sim.world();
        let p = place(w);
        if !flags::has(w, guard, flags::RESERVED5) {
            ran += (p.x - before.x).hypot(p.z - before.z);
        }
        nearest = nearest.min((p.x - from.x).hypot(p.z - from.z));
    }
    println!("heard the shot: ran {ran} m in 8 s, {nearest} m from it at the nearest");
    assert!(ran > 15.0 && nearest < 10.0, "{ran} {nearest}");
}

/// A player 30 m behind a guard's back is not noticed until a shot.
#[test]
#[ignore = "needs out/m2-26139947-2000, out/truth/26139947, out/physics/26139947 and libRustNative.so"]
fn a_guard_turns_to_a_shot_behind_it() {
    let a = &mut arena();
    let guard = a.put(PLAIN, 0.0);
    for _ in 0..30 {
        a.h.advance(FRAME);
    }
    let t = *a.h.sim.world().get::<Transform>(guard).unwrap();
    let (sin, cos) = t.rotation.y.to_radians().sin_cos();
    let behind = ground(a.h.sim.world(), t.position.x - 30.0 * sin, t.position.z - 30.0 * cos);
    teleport(a.h.sim.world_mut(), a.awake, behind);
    let least = |a: &mut Arena| {
        (0..90).fold(180.0_f32, |least, _| {
            a.heal_players();
            a.h.advance(FRAME);
            least.min(off(a.h.sim.world(), guard, a.awake))
        })
    };
    let silent = least(a);
    shot(a);
    let heard = least(a);
    println!("heard: {silent} degrees off the silent player at the least, {heard} after the shot");
    assert!(silent > 90.0 && heard < 20.0, "{silent} {heard}");
}
