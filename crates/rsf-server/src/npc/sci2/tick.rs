//! A scientist's frame: its turn in defaultWorkQueue (senses, FSM, networking), then its agent and
//! its gun.

use bevy_ecs::prelude::*;
use rsf_ai::scientist::graph;
use rsf_nav::NavMesh;

use super::host::Host;
use super::{Sci2Brain, doors, gun, is_brained, poses, senses};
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
/// (`animal::brain::frame`), then its agent's tick and its shooting component's Update. `None`: no
/// scientist; else whether its RunJob ran.
// TODO(exact): vanilla's agents tick after both FSM queues and the swimmers (TickEnabledComponents)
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
    let mut brain = world.entity_mut(e).take::<Sci2Brain>()?;
    let mut parts = brain.parts.take().map(Excl::into_inner)?;
    if queued {
        senses::tick(world, e, ai, grids, &mut parts, now);
    }
    let mut npc = world.remove_resource::<NpcAi>()?;
    let bound = parts.bound;
    let nav = take_nav(&mut npc, bound);
    let mut h = Host::new(world, ai, e, parts, nav, now);
    let mut net = None;
    if queued {
        if brain.fsm.current.is_none() {
            graph::start(&mut brain.fsm, &mut h);
        }
        brain.fsm.tick(&mut h);
        net = senses::networking_inputs(&h.w, e, &h.ai, &mut h.parts, now);
    }
    let moved = h.agent_tick();
    let (mut parts, nav) = h.finish(world, ai);
    let can_open = parts.agent.as_ref().filter(|_| moved).map(|a| a.p.can_open_doors);
    put_nav(&mut npc, bound, nav);
    world.insert_resource(npc);
    if let Some(can_open) = can_open {
        doors::try_open_doors(world, e, can_open);
    }
    if let Some(i) = net {
        crate::npc::networking::tick(world, e, &i);
    }
    world.entity_mut(e).insert(brain);
    gun::update(world, ai, e, &mut parts, now);
    if let Some(mut b) = world.get_mut::<Sci2Brain>(e) {
        b.parts = Some(Excl::new(parts));
    }
    poses::record(world, e, uid);
    Some(queued)
}
