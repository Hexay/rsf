//! Scientists (`ScientistNPC2`) running for cover from a player who stands in view.

use bevy_ecs::prelude::*;

use super::npc_sci2_fight::{PLAIN, arena};
use super::npc_targets::FRAME;
use crate::combat::state::CombatState;
use crate::entity::Transform;
use crate::entity::antihack::teleport;
use crate::math::Vec3;

/// Where vanilla's guards found cover (data/vectors/server/sci2-hide): the guard, its target's feet.
const PLACES: [(Vec3, Vec3); 3] = [
    (Vec3 { x: -593.64, y: 2.41, z: -187.5 }, Vec3 { x: -600.46, y: 2.36, z: -179.71 }),
    (Vec3 { x: -599.17, y: 2.79, z: -184.85 }, Vec3 { x: -599.74, y: 2.35, z: -175.03 }),
    (Vec3 { x: -595.4, y: 2.66, z: -185.96 }, Vec3 { x: -586.87, y: 2.39, z: -175.79 }),
];
/// The layers a scientist's sight stops at.
const SIGHT: i32 = 1_218_519_041;

/// Whether something stands between `to`'s eyes and both `npc`'s chest and head.
fn out_of_sight(w: &World, npc: Entity, to: Entity) -> bool {
    let [n, t] = [npc, to].map(|e| w.get::<Transform>(e).unwrap().position);
    let eye = rsf_physics::v3(t.x, t.y + 1.5, t.z);
    let physics = w.resource::<crate::physics::Physics>();
    [1.1, 1.5].iter().all(|up| {
        let d = rsf_physics::v3(n.x, n.y + up, n.z) - eye;
        let len = d.length();
        physics.game().trace(eye, d * (1.0 / len), 0.0, len, SIGHT, None).is_some()
    })
}

#[test]
#[ignore = "needs out/m2-26139947-2000, out/truth/26139947, out/physics/26139947 and libRustNative.so"]
fn a_guard_runs_out_of_a_players_sight() {
    let mut a = arena();
    let longest = PLACES.map(|(at, player)| {
        let w = a.h.sim.world_mut();
        let id = w.resource::<crate::truth::Prefabs>().id_of(&format!("assets/rust.ai/agents/npcplayer/humannpc/{PLAIN}")).unwrap();
        let npc = crate::entity::spawn::create_entity(w, id, at, Vec3::ZERO).unwrap();
        for _ in 0..30 {
            a.h.advance(FRAME);
        }
        teleport(a.h.sim.world_mut(), a.awake, player);
        // only a guard that fought counts: one that never noticed the player may just stand out of view
        let (mut longest, mut hidden, mut fought) = (0, 0, false);
        for _ in 0..1200 {
            a.heal_players();
            a.h.advance(FRAME);
            let w = a.h.sim.world();
            fought |= w.get::<CombatState>(a.awake).and_then(|s| s.last_attacker) == Some(npc);
            hidden = if fought && out_of_sight(w, npc, a.awake) { hidden + 1 } else { 0 };
            longest = longest.max(hidden);
        }
        let w = a.h.sim.world_mut();
        crate::entity::kill::kill(w, npc);
        teleport(w, a.awake, a.far);
        longest
    });
    println!("longest out of sight, in frames: {longest:?}");
    // all: a dogfight alone strays out of view at one of them
    assert!(longest.iter().all(|&n| n >= 30), "frames out of sight: {longest:?}");
}
