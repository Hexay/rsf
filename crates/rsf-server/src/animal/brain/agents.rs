//! `RustNavMeshAgent.TickEnabledComponents`: every Gen2 agent's tick in one pass, after both FSM
//! work queues and the swimmers, last enabled first. A brain's turn in its queue makes its agent
//! due (`queue::agent_due`); the pass moves the body (`place`).

use bevy_ecs::prelude::*;
use rsf_ai::agent::tick::Frame;

use super::{Ai, Brain, livestock, place, queue, trace};
use crate::entity::Transform;
use crate::npc::sci2;
use crate::sim::SimTime;

/// port: Rust.Ai.Gen2.RustNavMeshAgent.TickEnabledComponents
/// TODO(exact): vanilla writes the batched animals' transforms together at the pass's end.
#[crate::probe::hit]
pub fn frame(world: &mut World) {
    let due = queue::take_agents(world);
    if due.is_empty() {
        return trace::flush(world);
    }
    let now = crate::clocks::vanilla::time(world);
    let held = world.remove_resource::<Ai>();
    let none = held.is_none();
    let mut ai = held.unwrap_or_default();
    for e in due {
        if world.get::<Brain>(e).is_some() {
            step(world, &ai, e, now);
            trace::record(world, e);
        } else if !livestock::step_agent(world, e, now) {
            sci2::step_agent(world, &ai, e, now);
        }
    }
    trace::flush(world);
    if !none {
        world.insert_resource(std::mem::take(&mut ai));
    }
}

/// An animal's agent, and its pose on the body.
fn step(world: &mut World, ai: &Ai, e: Entity, now: f64) {
    let Some(at) = world.get::<Transform>(e).map(|t| [t.position.x, t.position.y, t.position.z]) else { return };
    let frame = Frame { dt: crate::determinism::start::delta(world), smooth_dt: world.resource::<SimTime>().smooth_delta(), time: now as f32 };
    let Some(mut brain) = world.get_mut::<Brain>(e) else { return };
    let Some(parts) = brain.parts.as_mut().map(|p| &mut p.0) else { return };
    if let (Some(a), Some(nav)) = (&mut parts.agent, &ai.nav) {
        a.tick(&nav.0, frame);
    }
    if let Some(p) = super::critter::asleep_pose(parts, at)
        && let Some(a) = &mut parts.agent
    {
        a.position = p;
    }
    if let Some(pose) = parts.agent.as_ref().map(|a| (a.position, a.rotation)) {
        place::place(world, e, pose);
    }
}
