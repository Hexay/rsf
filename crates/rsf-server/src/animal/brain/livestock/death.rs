//! A live livestock animal's death through its own FSM: `DeathTrans`, then `State_Dead` on its
//! next tick (bodies.rs `Kind::Dead`), whose ragdoll rides the tick's writes (live.rs).

use bevy_ecs::prelude::*;
use rsf_ai::animal::env::AnimalEnv;
use rsf_ai::fsm::{Fsm, Status};
use rsf_ai::livestock::{LivestockEnv, flags};
use rsf_ai::livestock_fsm::{self, Hit};

use super::SHADOW;
use super::host::Ls;
use crate::combat::hit::HitInfo;
use crate::truth::Prefabs;

/// port: Rust.Ai.Gen2.LivestockAnimalFSM.OnDied — false: `e`'s FSM doesn't drive it.
#[crate::probe::hit]
pub fn on_died(world: &World, e: Entity, info: Option<&HitInfo>) -> bool {
    let now = crate::clocks::vanilla::time(world);
    let live = SHADOW.with_borrow(|s| {
        s.as_ref().is_some_and(|(w, sh)| *w == world.id() && sh.animals.iter().any(|a| a.ls.entity == e && a.live && a.started(now)))
    });
    if live {
        super::with_animal(world, e, |fsm, ls, _, _| {
            trigger(fsm, ls, info);
        });
    }
    live
}

/// `OnDied`'s body on its FSM; vanilla's return.
pub(super) fn trigger(fsm: &mut Fsm<Ls>, ls: &mut Ls, info: Option<&HitInfo>) -> bool {
    let hit = info.map(|i| {
        let n = i.attack_normal();
        Hit { attack_normal: [n.x, n.y, n.z], damage_total: i.damage_types.total() }
    });
    ls.hit = hit;
    ls.h.parts.death_hit = hit.map(|h| h.attack_normal);
    let h = ls.handles;
    livestock_fsm::on_died(ls, fsm, &h, hit.as_ref(), ())
}

/// port: Rust.Ai.Gen2.State_Dead.OnStateEnter (an `INaturalDeathPose` owner)
#[crate::probe::hit]
pub(super) fn enter(env: &mut Ls) -> Status {
    let Some(mut dead) = env.world().resource::<Prefabs>().deaths.get(&env.prefab_id).cloned() else {
        env.start_ragdoll();
        return Status::NONE;
    };
    let lying = env.is_lying_down();
    let Some(wait) = dead.pose_wait(env.h.parts.death_hit.is_none(), lying) else { return dead.enter(env) };
    if !lying {
        env.owner().1.set_flag_networked(flags::SLEEPING, true);
    }
    env.reset_path();
    env.invoke_ragdoll(wait);
    Status::NONE
}
