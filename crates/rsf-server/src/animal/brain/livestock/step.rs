//! A livestock animal's motion outside its FSM turn: the agent pass and the montage's invoke.

use bevy_ecs::prelude::*;

use super::super::{montage, place};
use super::{Animal, SHADOW, Shadow};

/// Live livestock `e`'s agent in the agent pass (`brain::agents`); false: it is none.
pub(in super::super) fn step_agent(world: &mut World, e: Entity, now: f64) -> bool {
    let moved = SHADOW.with_borrow_mut(|s| {
        let (id, sh) = s.as_mut()?;
        if *id != world.id() {
            return None;
        }
        let i = sh.animals.iter().position(|a| a.ls.entity == e && a.live)?;
        let mut animals = std::mem::take(&mut sh.animals);
        step(world, sh, &mut animals[i], now);
        let pose = animals[i].ls.h.parts.agent.as_ref().map(|g| (g.position, g.rotation));
        sh.animals = animals;
        Some(pose)
    });
    if let Some(Some(pose)) = moved {
        place::place(world, e, pose);
    }
    moved.is_some()
}

/// `a`'s agent tick on the shared navmesh, its moves traced; its montage.
pub(super) fn step(world: &World, sh: &mut Shadow, a: &mut Animal, now: f64) {
    let ls = &mut a.ls;
    ls.h.nav = sh.nav.take();
    let was = ls.h.parts.agent.as_ref().is_some_and(|g| g.following);
    let from = ls.h.parts.agent.as_ref().map(|g| (g.position, g.rotation));
    ls.h.agent_tick();
    if let Some(g) = ls.h.parts.agent.as_ref().filter(|g| from != Some((g.position, g.rotation))) {
        sh.trace.pose(ls.id, g, ls.h.dt, now);
    }
    if was && let Some(g) = ls.h.parts.agent.as_ref().filter(|g| !g.following) {
        sh.trace.arrived(ls.id, g.position, now);
    }
    // under lockstep PlayServerTick is the invoke list's (montage.rs, `run_montage`); the queue ops ride the writes
    if !world.contains_resource::<crate::entity::invoke_handler::InvokeHandler>() {
        ls.h.montage_tick();
        ls.h.montage_invokes.clear();
    }
    sh.nav = ls.h.nav.take();
}

/// port: Rust.Ai.Gen2.RootMotionPlayer.PlayServerTick — lockstep's invoke on live animal `e`:
/// its clip stepped by the frame's dt, a finished clip's `CancelInvoke` queued and its unpause's
/// `Warp` onto the navmesh placed. False: not hosted.
#[crate::probe::hit]
pub(in super::super) fn run_montage(world: &mut World, e: Entity) -> bool {
    let dt = crate::determinism::start::delta(world);
    let ran = SHADOW.with_borrow_mut(|s| {
        let (id, sh) = s.as_mut()?;
        if *id != world.id() {
            return None;
        }
        let a = sh.animals.iter_mut().find(|a| a.ls.entity == e && a.live)?;
        a.ls.h.dt = dt;
        // TODO(exact): livestock clips play in place (prefab.rs), so no root-motion move lands
        a.ls.h.nav = sh.nav.take();
        let moved = a.ls.h.montage_tick();
        sh.nav = a.ls.h.nav.take();
        let pose = a.ls.h.parts.agent.as_ref().filter(|_| moved).map(|g| (g.position, g.rotation));
        Some((std::mem::take(&mut a.ls.h.montage_invokes), pose))
    });
    let Some((ops, pose)) = ran else { return false };
    montage::queue(world, e, &ops);
    if let Some(pose) = pose {
        place::place(world, e, pose);
    }
    true
}
