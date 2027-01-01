//! A scientist's frame: its turn in defaultWorkQueue (senses, FSM, networking), its agent in the
//! agent pass, its gun after ServerMgr.Update.

use bevy_ecs::prelude::*;
use rsf_ai::scientist::graph;
use rsf_nav::NavMesh;

use super::host::{Host, place};
use super::{Parts, Sci2Brain, doors, gun, is_brained, poses, senses};
use crate::animal::brain::sight::Grids;
use crate::animal::brain::{Ai, Excl, queue};
use crate::entity::Networkable;
use crate::npc::brain::NpcAi;

/// The bound navmesh, moved out of `ai` for a tick (`put_nav` returns it).
fn take_nav(ai: &mut NpcAi, bound: Option<usize>) -> Option<NavMesh> {
    match bound {
        Some(i) => ai.ind.get_mut(i)?.nav.take().map(Excl::into_inner),
        None => ai.nav.take().map(Excl::into_inner),
    }
}

fn put_nav(ai: &mut NpcAi, bound: Option<usize>, nav: Option<NavMesh>) {
    let slot = match bound {
        Some(i) => match ai.ind.get_mut(i) {
            Some(m) => &mut m.nav,
            None => return,
        },
        None => &mut ai.nav,
    };
    if let Some(n) = nav {
        *slot = Some(Excl::new(n));
    }
}

/// port: FSMComponent.TickFSMWorkQueue.RunJob — scientist `e`'s turn in defaultWorkQueue
/// (`animal::brain::frame`). `None`: no scientist; else whether its RunJob ran.
#[crate::probe::hit]
pub(crate) fn run_job(world: &mut World, ai: &mut Ai, grids: &Grids, e: Entity, now: f64) -> Option<bool> {
    if !is_brained(world, e) || !world.contains_resource::<NpcAi>() {
        return None;
    }
    let uid = world.get::<Networkable>(e).map_or(0, |n| n.id.0);
    let queued = queue::runs(world, uid, now);
    if world.get::<crate::combat::hurt::Combat>(e).is_some_and(|c| c.dead) {
        return Some(queued);
    }
    queue::agent_due(world, e);
    queue::gun_due(world, e);
    if !queued {
        return Some(false);
    }
    let mut brain = world.entity_mut(e).take::<Sci2Brain>()?;
    let mut parts = brain.parts.take().map(Excl::into_inner)?;
    senses::tick(world, e, ai, grids, &mut parts, now);
    let mut npc = world.remove_resource::<NpcAi>()?;
    let bound = parts.bound;
    let nav = take_nav(&mut npc, bound);
    let mut h = Host::new(world, ai, e, parts, nav, npc, now);
    if brain.fsm.current.is_none() {
        graph::start(&mut brain.fsm, &mut h);
    }
    brain.fsm.tick(&mut h);
    let net = senses::networking_inputs(&h.w, e, &h.ai, &mut h.parts, now);
    let (parts, nav, mut npc) = h.finish(world, ai);
    put_nav(&mut npc, bound, nav);
    world.insert_resource(npc);
    if let Some(i) = net {
        crate::npc::networking::tick(world, e, &i);
    }
    brain.parts = Some(Excl::new(parts));
    world.entity_mut(e).insert(brain);
    Some(true)
}

/// Scientist `e`'s parts lent to `f`; `None`: no brain.
fn lent<R>(world: &mut World, e: Entity, f: impl FnOnce(&mut World, &mut Parts) -> R) -> Option<R> {
    let mut parts = world.get_mut::<Sci2Brain>(e)?.parts.take().map(Excl::into_inner)?;
    let r = f(world, &mut parts);
    if let Some(mut b) = world.get_mut::<Sci2Brain>(e) {
        b.parts = Some(Excl::new(parts));
    }
    Some(r)
}

/// Scientist `e`'s agent in the agent pass (`animal::brain::agents`): its tick, its pose on the
/// body, the doors it reaches.
pub(crate) fn step_agent(world: &mut World, ai: &Ai, e: Entity, now: f64) {
    let can_open = lent(world, e, |world, parts| {
        let eye = senses::eye_rotation(world, e, ai, parts, now);
        // lockstep's Time.time, as the Gen1 brains
        let frame = crate::npc::agent_frame(world, crate::determinism::start::time(world));
        let bound = parts.bound;
        let a = parts.agent.as_mut()?;
        a.ext.eye_forward = eye.map(|q| rsf_ai::math::rotate(q, [0.0, 0.0, 1.0]));
        let moved = world.get_resource_mut::<NpcAi>().is_some_and(|mut npc| {
            let npc = &mut *npc;
            let slot = match bound {
                Some(i) => npc.ind.get_mut(i).and_then(|m| m.nav.as_mut()),
                None => npc.nav.as_mut(),
            };
            slot.is_some_and(|nav| a.tick(nav.get_mut(), frame))
        });
        place(world, e, a.position, a.rotation);
        moved.then_some(a.p.can_open_doors)
    });
    if let Some(Some(can_open)) = can_open {
        doors::try_open_doors(world, e, can_open);
    }
    let uid = world.get::<Networkable>(e).map_or(0, |n| n.id.0);
    poses::record(world, e, uid);
}

/// Every awake scientist's `NpcShootingComponent.Update`: Unity runs it after ServerMgr's.
pub fn guns(world: &mut World) {
    let due = queue::take_guns(world);
    if due.is_empty() {
        return;
    }
    let now = crate::clocks::vanilla::time(world);
    let held = world.remove_resource::<Ai>();
    let none = held.is_none();
    let mut ai = held.unwrap_or_default();
    for e in due {
        if !world.get::<crate::combat::hurt::Combat>(e).is_some_and(|c| c.dead) {
            lent(world, e, |world, parts| gun::update(world, &mut ai, e, parts, now));
        }
    }
    if !none {
        world.insert_resource(ai);
    }
}
