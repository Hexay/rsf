//! Scientists (`ScientistNPC2`) coming at a player from the side.

use super::metabolism_fixture::give;
use super::npc_sci2_fight::{PLAIN, arena};
use super::npc_sci2_hide::{PLACES, out_of_sight};
use super::npc_sci2_rush::AK47;
use super::npc_targets::FRAME;
use crate::base::flags;
use crate::combat::damage::BULLET;
use crate::combat::hurt_call::hurt_amount;
use crate::combat::state::CombatState;
use crate::entity::Transform;
use crate::entity::antihack::teleport;
use crate::math::Vec3;

/// A healthy, armed player who leaves while the guard is in cover is not rushed: back out and with nobody to see, the guard
/// sneaks to the side of where the player was and waits there crouched, as both guards of the vanilla session did.
#[test]
#[ignore = "needs out/m2-26139947-2000, out/truth/26139947, out/physics/26139947 and libRustNative.so"]
fn a_guard_flanks_a_healthy_player_who_left() {
    let a = &mut arena();
    give(&mut a.h, 1, AK47, 1);
    let (at, player) = PLACES[2];
    let w = a.h.sim.world_mut();
    let id = w.resource::<crate::truth::Prefabs>().id_of(&format!("assets/rust.ai/agents/npcplayer/humannpc/{PLAIN}")).unwrap();
    let guard = crate::entity::spawn::create_entity(w, id, at, Vec3::ZERO).unwrap();
    for _ in 0..30 {
        a.h.advance(FRAME);
    }
    teleport(a.h.sim.world_mut(), a.awake, player);
    hurt_amount(a.h.sim.world_mut(), guard, 1.0, BULLET, Some(a.awake), false);
    // a guard knows for a second more where a lost target is
    let (mut fought, mut hidden) = (false, 0);
    let left = (0..3000).find(|_| {
        a.heal_players();
        a.h.advance(FRAME);
        let w = a.h.sim.world();
        fought |= w.get::<CombatState>(a.awake).and_then(|s| s.last_attacker) == Some(guard);
        hidden = if fought && out_of_sight(w, guard, a.awake) { hidden + 1 } else { 0 };
        hidden >= 60
    });
    assert!(left.is_some(), "the guard never hid");
    teleport(a.h.sim.world_mut(), a.awake, a.far);
    let (mut sneaked, mut waited) = (0.0_f32, 0);
    for _ in 0..1800 {
        let before = a.h.sim.world().get::<Transform>(guard).unwrap().position;
        a.heal_players();
        a.h.advance(FRAME);
        let w = a.h.sim.world();
        let p = w.get::<Transform>(guard).unwrap().position;
        let step = (p.x - before.x).hypot(p.z - before.z);
        let crouched = flags::has(w, guard, flags::RESERVED5);
        if crouched {
            sneaked += step;
        }
        waited = if crouched && sneaked > 10.0 && step < 1e-4 { waited + 1 } else { 0 };
        if waited == 300 {
            break;
        }
    }
    println!("sneaked {sneaked} m, then waited {waited} frames");
    // a rush, rare and only after 10 s, runs upright
    assert!(sneaked > 10.0, "{sneaked}");
    assert_eq!(waited, 300);
}
