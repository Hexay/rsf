//! Scientists (`ScientistNPC2`) running for cover from a player who stands in view.

use bevy_ecs::prelude::*;

use super::npc_sci2_fight::{PLAIN, arena};
use super::npc_targets::{Arena, FRAME};
use crate::base::flags;
use crate::combat::state::CombatState;
use crate::entity::Transform;
use crate::entity::antihack::teleport;
use crate::math::Vec3;

/// Where vanilla's guards found cover (data/vectors/server/sci2-hide): the guard, its target's feet.
pub(super) const PLACES: [(Vec3, Vec3); 3] = [
    (Vec3 { x: -593.64, y: 2.41, z: -187.5 }, Vec3 { x: -600.46, y: 2.36, z: -179.71 }),
    (Vec3 { x: -599.17, y: 2.79, z: -184.85 }, Vec3 { x: -599.74, y: 2.35, z: -175.03 }),
    (Vec3 { x: -595.4, y: 2.66, z: -185.96 }, Vec3 { x: -586.87, y: 2.39, z: -175.79 }),
];
/// The layers a scientist's sight stops at.
const SIGHT: i32 = 1_218_519_041;

/// Whether something stands between `to`'s eyes and both `npc`'s chest and head.
pub(super) fn out_of_sight(w: &World, npc: Entity, to: Entity) -> bool {
    let [n, t] = [npc, to].map(|e| w.get::<Transform>(e).unwrap().position);
    let eye = rsf_physics::v3(t.x, t.y + 1.5, t.z);
    let physics = w.resource::<crate::physics::Physics>();
    [1.1, 1.5].iter().all(|up| {
        let d = rsf_physics::v3(n.x, n.y + up, n.z) - eye;
        let len = d.length();
        physics.game().trace(eye, d * (1.0 / len), 0.0, len, SIGHT, None).is_some()
    })
}

/// What a player standing at one of [`PLACES`] sees of a guard in 40 s.
#[derive(Debug, Default)]
struct Seen {
    /// The longest time out of sight after its first hit, in frames.
    longest: usize,
    /// Hits after it was out of sight for a second.
    hits_after: usize,
    /// Times it stepped back into view after a second or more out of sight.
    returns: usize,
    /// Frames it crouched out of sight.
    crouched: usize,
}

fn watch(a: &mut Arena) -> [Seen; 3] {
    PLACES.map(|(at, player)| {
        let w = a.h.sim.world_mut();
        let id = w.resource::<crate::truth::Prefabs>().id_of(&format!("assets/rust.ai/agents/npcplayer/humannpc/{PLAIN}")).unwrap();
        let npc = crate::entity::spawn::create_entity(w, id, at, Vec3::ZERO).unwrap();
        for _ in 0..30 {
            a.h.advance(FRAME);
        }
        let w = a.h.sim.world_mut();
        teleport(w, a.awake, player);
        crate::combat::hurt_call::hurt_amount(w, npc, 1.0, crate::combat::damage::BULLET, Some(a.awake), false);
        // only a guard that fought counts: one that never noticed the player may just stand out of view
        let (mut seen, mut hidden, mut fought) = (Seen::default(), 0, false);
        for _ in 0..1200 {
            a.heal_players();
            a.h.advance(FRAME);
            let w = a.h.sim.world();
            fought |= w.get::<CombatState>(a.awake).and_then(|s| s.last_attacker) == Some(npc);
            let before = hidden;
            hidden = if fought && out_of_sight(w, npc, a.awake) { hidden + 1 } else { 0 };
            seen.returns += usize::from(before >= 30 && hidden == 0);
            seen.longest = seen.longest.max(hidden);
            seen.hits_after += usize::from(seen.longest >= 30 && crate::combat::state::health(w, a.awake) < 100.0);
            seen.crouched += usize::from(hidden > 0 && flags::has(w, npc, flags::RESERVED5));
        }
        let w = a.h.sim.world_mut();
        crate::entity::kill::kill(w, npc);
        teleport(w, a.awake, a.far);
        seen
    })
}

#[test]
#[ignore = "needs out/m2-26139947-2000, out/truth/26139947, out/physics/26139947 and libRustNative.so"]
fn a_guard_hides_from_a_player_and_comes_back_to_shoot() {
    let mut a = arena();
    // an unarmed player gets rushed out of every cover (Trans_TargetIsUndergeared)
    super::metabolism_fixture::give(&mut a.h, 1, super::npc_sci2_rush::AK47, 1);
    let seen = watch(&mut a);
    println!("{seen:?}");
    // all: a dogfight alone strays out of view at one of them
    assert!(seen.iter().all(|s| s.longest >= 30), "hides: {seen:?}");
    assert!(seen.iter().all(|s| s.hits_after > 0), "comes back: {seen:?}");
    // PopOut follows 5 to 10 s in cover; without it guards stray back into view once at most. At the third place a flank takes one return
    assert!(seen.iter().filter(|s| s.returns > 1).count() >= 2, "pops out: {seen:?}");
    assert!(seen.iter().any(|s| s.crouched > 0), "crouches in cover: {seen:?}");
}
