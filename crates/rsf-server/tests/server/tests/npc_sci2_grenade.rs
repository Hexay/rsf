//! Scientists (`ScientistNPC2`) throwing grenades.

use bevy_ecs::prelude::*;

use super::metabolism_fixture::give;
use super::npc_sci2_fight::{PLAIN, arena};
use super::npc_sci2_hide::PLACES;
use super::npc_sci2_rush::AK47;
use super::npc_targets::{Arena, FRAME};
use super::npc_throw::{AT, ground};
use crate::base::flags;
use crate::combat::damage::BULLET;
use crate::combat::hurt_call::hurt_amount;
use crate::combat::state::CombatState;
use crate::entity::antihack::teleport;
use crate::entity::invoke_handler::InvokeHandler;
use crate::entity::{Networkable, Transform};
use crate::math::Vec3;
use crate::weapons::explosive::has_flag;

const SMOKE: &str = "assets/rust.ai/agents/npcplayer/humannpc/scientist/gen2/scientist2.grenade.smoke.deployed.prefab";

#[derive(Debug)]
struct Thrown {
    id: u64,
    frame: usize,
    /// How far from the player it lit, in metres.
    lit: Option<f32>,
}

/// A player in the open 25 m ahead is safe behind lit smoke, and shot once it is gone.
#[test]
#[ignore = "needs out/m2-26139947-2000, out/truth/26139947, out/physics/26139947 and libRustNative.so"]
fn a_guard_does_not_see_through_smoke() {
    let a = &mut arena();
    let w = a.h.sim.world_mut();
    let middle = ground(w, AT.0, AT.1 + 12.0);
    let smoke = crate::events::smoke_grenade::spawn(w, SMOKE, middle, 45.0).unwrap();
    crate::events::smoke_grenade::explode(w, smoke);
    let guard = a.put(PLAIN, 0.0);
    for _ in 0..30 {
        a.h.advance(FRAME);
    }
    let w = a.h.sim.world_mut();
    let ahead = ground(w, AT.0, AT.1 + 25.0);
    teleport(w, a.awake, ahead);
    let shot = |a: &mut Arena| {
        (0..150).any(|_| {
            a.heal_players();
            a.h.advance(FRAME);
            a.h.sim.world().get::<CombatState>(a.awake).and_then(|s| s.last_attacker) == Some(guard)
        })
    };
    let through = shot(a);
    crate::entity::kill::kill(a.h.sim.world_mut(), smoke);
    let after = shot(a);
    println!("heard: shot through smoke {through}, after it {after}");
    assert!(!through && after);
}

/// A player who stays where the guard lost sight of them gets a smoke grenade, and the next one only a minute later,
/// also on a server without lockstep's invoke list.
#[test]
#[ignore = "needs out/m2-26139947-2000, out/truth/26139947, out/physics/26139947 and libRustNative.so"]
fn a_guard_throws_smoke_at_a_player_who_stays_put_once_a_minute() {
    let a = &mut arena();
    give(&mut a.h, 1, AK47, 1);
    let (at, player) = PLACES[2];
    let w = a.h.sim.world_mut();
    w.remove_resource::<InvokeHandler>();
    let prefabs = w.resource::<crate::truth::Prefabs>();
    let [id, smoke] = [&format!("assets/rust.ai/agents/npcplayer/humannpc/{PLAIN}"), SMOKE].map(|p| prefabs.id_of(p).unwrap());
    let guard = crate::entity::spawn::create_entity(w, id, at, Vec3::ZERO).unwrap();
    for _ in 0..30 {
        a.h.advance(FRAME);
    }
    teleport(a.h.sim.world_mut(), a.awake, player);
    hurt_amount(a.h.sim.world_mut(), guard, 1.0, BULLET, Some(a.awake), false);
    let mut thrown: Vec<Thrown> = Vec::new();
    for frame in 0..5400 {
        a.heal_players();
        a.h.advance(FRAME);
        let w = a.h.sim.world_mut();
        let flying: Vec<(Entity, u64, Vec3)> =
            w.query::<(Entity, &Networkable, &Transform)>().iter(w).filter(|(_, n, _)| n.prefab_id == smoke).map(|(e, n, t)| (e, n.id.0, t.position)).collect();
        for (e, id, p) in flying {
            if !thrown.iter().any(|t| t.id == id) {
                thrown.push(Thrown { id, frame, lit: None });
            }
            let t = thrown.iter_mut().find(|t| t.id == id).unwrap();
            if t.lit.is_none() && has_flag(w, e, flags::ON) {
                t.lit = Some((p.x - player.x).hypot(p.z - player.z));
            }
        }
        if thrown.len() == 2 && thrown.iter().all(|t| t.lit.is_some()) {
            break;
        }
    }
    println!("heard: grenades {thrown:?}");
    assert_eq!(thrown.len(), 2, "{thrown:?}");
    assert!(thrown.iter().all(|t| t.lit.is_some_and(|d| d < 8.0)), "{thrown:?}");
    let apart = (thrown[1].frame - thrown[0].frame) as f32 * FRAME.as_secs_f32();
    assert!(apart > 60.0, "{apart} s apart");
}
