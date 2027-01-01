//! One brain's tick: senses, the FSM (an animal graph on [`Host`], a predator's on
//! `predator::Predator` over it: predator_tick.rs), then the world writes the host queued, landed
//! once the brain is back. The agent ticks later (agents.rs).

use bevy_ecs::prelude::*;
use rsf_ai::animal::{basic, critter};
use rsf_ai::math::V3;
use rsf_ai::senses::Facts;

use super::host::{Host, pose_of};
use super::place::place;
use super::{Ai, Brain, Excl, Graph, Parts};
use crate::combat::hurt::Combat;
use crate::entity::Transform;
use crate::entity::rpc::rpc_to_group;
use crate::rand::lend::give_back_detached;
use crate::truth::StringPool;
use crate::world::layers::TerrainLayers;

/// The world writes a host queued, left once its lends are back.
pub(super) struct Left {
    /// The owner's pose after the tick and whether its agent moved it.
    pub pose: (V3, [f32; 4]),
    pub moved: bool,
    pub sends: Vec<(&'static str, Vec<u8>)>,
    pub flags: Vec<(i32, bool)>,
    pub bite: Option<(u64, super::bite::BiteParams)>,
    pub ragdoll: bool,
    pub montage_invokes: Vec<bool>,
    pub heal: bool,
}

/// `h`'s navmesh, layers and draws back to `ai`, `layers` and the world; its parts and writes.
pub(super) fn give_back(world: &mut World, ai: &mut Ai, layers: &mut Option<TerrainLayers>, h: Host) -> (Parts, Left) {
    let Host { parts, nav, layers: l, rand, pose, target, bite_now, ragdoll_now, sends, flags, montage_invokes, heal, .. } = h;
    ai.nav = nav.map(Excl);
    *layers = l;
    give_back_detached(world, rand);
    let at = parts.agent.as_ref().map_or(pose, |a| (a.position, a.rotation));
    let bite = bite_now.then(|| target.as_ref().map(|f: &Facts| f.id)).flatten().map(|t| (t, super::bite::params(&parts.prefab)));
    let moved = parts.agent.is_some();
    (parts, Left { moved, pose: at, sends, flags, bite, ragdoll: ragdoll_now, montage_invokes, heal })
}

/// `l`'s writes, its brain back on `e`; `place` = the agent's pose goes to the transform.
pub(super) fn land(world: &mut World, e: Entity, l: Left, place_pose: bool) {
    if place_pose && l.moved {
        place(world, e, l.pose);
    }
    if l.heal {
        let max = crate::combat::health_port::max_health(world, e);
        crate::combat::health_port::set_health_and_send(world, e, max);
    }
    for (flag, on) in l.flags {
        super::critter::set_networked_flag(world, e, flag, on);
    }
    for (name, args) in l.sends {
        let id = world.resource::<StringPool>().get(name);
        rpc_to_group(world, e, id, args);
    }
    super::montage::queue(world, e, &l.montage_invokes);
    if let Some((t, b)) = l.bite {
        super::bite::do_damage(world, e, t, &b, l.pose);
    }
    if l.ragdoll {
        super::death::start_ragdoll(world, e);
    }
}

/// `queued`: the senses + FSM tick run this frame (`super::queue`). Whether its agent ticks too
/// (`super::agents`): not a dead or ragdolled one's.
pub(super) fn tick(world: &mut World, e: Entity, ai: &mut Ai, grids: &super::sight::Grids, layers: &mut Option<TerrainLayers>, restore: Option<super::restore::Entry>, queued: bool) -> bool {
    let Some(mut brain) = world.entity_mut(e).take::<Brain>() else { return false };
    let (Some(parts), Some(tf)) = (brain.parts.take(), world.get::<Transform>(e).cloned()) else { return false };
    let now = crate::clocks::vanilla::time(world);
    let mut parts = parts.into_inner();
    let pose = pose_of(&parts, &tf);
    if parts.ragdoll_at.is_some_and(|t| now >= t) {
        parts.ragdoll_at = None;
        brain.parts = Some(Excl(parts));
        world.entity_mut(e).insert(brain);
        super::death::start_ragdoll(world, e);
        return false;
    }
    if world.get::<Combat>(e).is_some_and(|c| c.dead) && brain.fsm.current() == Some(brain.handles.dead) {
        brain.parts = Some(Excl(parts));
        world.entity_mut(e).insert(brain);
        return false;
    }
    let fire_melee = queued && super::sight::perceive(world, e, ai, grids, &mut parts, pose, now);
    if queued {
        super::encounter::tick(world, e, ai, &mut brain, &mut parts, now);
    }
    if let Some(r) = &restore {
        super::restore::seed_target(&mut parts.senses, r);
        super::restore::seed_health(world, e, r);
    }
    let target = super::sight::target_facts(world, e, ai, &parts.senses);
    let is_critter = parts.critter.is_some();
    let mut h = Host::lend(world, e, ai, layers, parts, pose, target);
    let mut net = None;
    let mut writes = None;
    match &mut brain.fsm {
        Graph::Animal(fsm) => {
            if fsm.current.is_none() {
                match h.parts.critter.is_some() {
                    true => critter::start(fsm, &mut h),
                    false => basic::start(fsm, &mut h),
                }
            }
            if let Some(rec) = &restore {
                super::restore::enter(fsm, &mut h, rec);
            }
            if queued {
                if is_critter { h.close_connections = super::critter::close_connections(world, fsm, h.pose.0, now as f32); }
                fsm.tick(&mut h);
                let at = h.parts.agent.as_ref().map_or(h.pose, |a| (a.position, a.rotation));
                net = super::networking::inputs(world, e, ai, &mut h.parts, at, now);
            }
        }
        Graph::Predator(g) => {
            let ticking = super::predator_tick::Ticking { queued, fire_melee, restore: restore.as_ref() };
            let (back, w, n) = super::predator_tick::tick(world, e, ai, g, h, ticking);
            (h, writes, net) = (back, Some(w), n);
        }
    }
    h.agent_settle();
    super::critter::keep_asleep_pose(&mut h.parts, [tf.position.x, tf.position.y, tf.position.z]);
    let (mut parts, left) = give_back(world, ai, layers, h);
    // the FSM's own moves (Warp, root motion) write the transform at once
    let fsm_moved = left.pose != pose;
    let frog = super::frog::take_queued(&mut parts);
    brain.parts = Some(Excl(parts));
    world.entity_mut(e).insert(brain);
    super::with_ai(world, ai, |world| {
        if let Some(q) = frog {
            super::frog::queue(world, e, q);
        }
        land(world, e, left, fsm_moved);
        if let Some(w) = writes {
            super::predator_tick::land(world, e, w);
        }
    });
    if let Some(i) = net {
        crate::npc::networking::tick(world, e, &i);
    }
    true
}
