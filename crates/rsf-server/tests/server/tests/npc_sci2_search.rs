//! Scientists (`ScientistNPC2`) looking for a player they lost.

use bevy_ecs::prelude::*;

use super::npc_sci2_fight::arena;
use super::npc_sci2_rush::lose;
use super::npc_targets::FRAME;
use crate::base::flags;
use crate::entity::Transform;

/// The guard and the nearer ally rush to where the player was; the other ally only comes looking when told to.
#[test]
#[ignore = "needs out/m2-26139947-2000, out/truth/26139947, out/physics/26139947 and libRustNative.so"]
fn guards_search_for_a_lost_player_together() {
    let a = &mut arena();
    let (guard, [near, far], seen) = lose(a, 40.0, [12.0, 16.0]);
    let guards = [guard, near, far];
    let place = |w: &World, e: Entity| w.get::<Transform>(e).unwrap().position;
    let (mut sneaked, mut farthest) = ([0.0_f32; 3], 0.0_f32);
    for _ in 0..1800 {
        let before = guards.map(|e| place(a.h.sim.world(), e));
        a.h.advance(FRAME);
        let w = a.h.sim.world();
        for (i, e) in guards.into_iter().enumerate().filter(|&(_, e)| flags::has(w, e, flags::RESERVED5)) {
            let p = place(w, e);
            sneaked[i] += (p.x - before[i].x).hypot(p.z - before[i].z);
            farthest = farthest.max((p.x - seen.x).hypot(p.z - seen.z));
        }
    }
    println!("metres sneaked in 60 s by the guard, its partner and the other ally: {sneaked:?}, at most {farthest} m from the player's place");
    assert!(sneaked.iter().all(|&m| m > 15.0), "{sneaked:?}");
}
