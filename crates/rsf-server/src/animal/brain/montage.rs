//! `RootMotionPlayer.PlayServerTick`: `PlayServer`'s `InvokeRepeating(PlayServerTickAction, 0, 0)`
//! (a 0 repeat: due every frame, invoke_tick.rs) steps the current clip in InvokeHandler.LateUpdate,
//! after the frame's whole FSM queue and NPCNetworking sends; `StopServer` cancels it. Under
//! `+rsf.lockstep` it is on vanilla's list (key: the owner, this method); without, `land_due` runs
//! every playing brain's in the late slot.

use bevy_ecs::prelude::*;
use rsf_ai::math;

use super::host::{Host, RmCurves, pose_of};
use super::{Ai, Brain, Excl, Parts, tick};
use crate::entity::invoke_handler::{InvokeAction, InvokeHandler, Key};
use crate::entity::{Networkable, Transform};
use crate::world::layers::TerrainLayers;

pub const PLAY_SERVER_TICK: &str = "RootMotionPlayer.PlayServerTick";

/// A host's `InvokeRepeating` (true) / `CancelInvoke` (false) of `PlayServerTick` on `e`, in order,
/// as `QueueAdd` / `QueueRemove` under lockstep.
pub(super) fn queue(world: &mut World, e: Entity, ops: &[bool]) {
    if ops.is_empty() || !world.contains_resource::<InvokeHandler>() {
        return;
    }
    let Some(id) = world.get::<Networkable>(e).map(|n| n.id.0) else { return };
    let a = InvokeAction { key: Key::named(e, PLAY_SERVER_TICK), id, initial: 0.0, repeat: 0.0, random: 0.0 };
    let mut h = world.resource_mut::<InvokeHandler>();
    for &add in ops {
        if add { h.queue_add(a) } else { h.queue_remove(a) }
    }
}

/// Without lockstep, in InvokeHandler.LateUpdate's slot after the predators' invokes: every brain
/// with a playing clip. TODO(exact): their order among the frame's other invokes (no list).
pub fn land_due(world: &mut World) {
    if world.contains_resource::<InvokeHandler>() {
        return;
    }
    let playing: Vec<Entity> = crate::entity::net_cached::with_query::<(Entity, &Brain), (), _>(world, |q, w| {
        q.iter(w).filter(|(_, b)| b.parts.as_ref().is_some_and(|p| p.0.current.is_some())).map(|(e, _)| e).collect()
    });
    for e in playing {
        run(world, e);
    }
}

/// `PlayServerTick` on brain `e`: its host lent for the step, the writes landed (the transform only
/// when a root-motion clip moved it). Gotcha: the parts leave the Brain in place; a take + insert
/// of the component would move its table row and so the next pass's brain order.
pub fn run(world: &mut World, e: Entity) {
    let Some(tf) = world.get::<Transform>(e).cloned() else { return };
    let Some(parts) = world.get_mut::<Brain>(e).and_then(|mut b| b.parts.take()) else { return };
    let Some(mut ai) = world.remove_resource::<Ai>() else {
        put_back(world, e, parts);
        return;
    };
    let mut layers = world.remove_resource::<TerrainLayers>();
    let parts = parts.into_inner();
    let pose = pose_of(&parts, &tf);
    let mut h = Host::lend(world, e, &mut ai, &mut layers, parts, pose, None);
    let moves = h.montage_tick();
    let (parts, left) = tick::give_back(world, &mut ai, &mut layers, h);
    put_back(world, e, Excl(parts));
    if let Some(l) = layers {
        world.insert_resource(l);
    }
    world.insert_resource(ai);
    tick::land(world, e, left, moves);
}

fn put_back(world: &mut World, e: Entity, parts: Excl<Parts>) {
    if let Some(mut b) = world.get_mut::<Brain>(e) {
        b.parts = Some(parts);
    }
}

impl Host {
    /// The step of `PlayServerTick`: the current clip's end stops it (`StopServer(interrupt:
    /// false)`: cancel, unpause). Whether a root-motion clip moved the owner.
    pub(super) fn montage_tick(&mut self) -> bool {
        let Some(i) = self.parts.current else { return false };
        let rm = self.parts.clips[i].rm.is_some();
        if rm {
            self.root_motion_tick(i);
        } else {
            self.parts.clips[i].m.tick(self.dt);
        }
        if !self.parts.clips[i].m.playing {
            self.parts.current = None;
            self.montage_invokes.push(false);
            self.unpause(i);
        }
        rm
    }

    /// port: Rust.Ai.Gen2.RootMotionPlayer.PlayServerTick
    /// The `rmData` branch for clip `i`: `Step` from the owner's pose, then `Agent.Move` by the
    /// nav-space delta (`constrainToNavmesh`, which `Reset` sets) or the position, then the rotation.
    #[crate::probe::hit]
    fn root_motion_tick(&mut self, i: usize) {
        let (mut loc, mut rot) = self.parts.agent.as_ref().map_or(self.pose, |a| (a.position, a.rotation));
        let prefab = self.parts.prefab.clone();
        let c = &mut self.parts.clips[i];
        let Some(s) = c.rm.as_deref_mut() else { return };
        let name = s.rm.as_ref().map(|d| d.name.clone()).unwrap_or_default();
        let playing = s.step(&mut RmCurves::of(&prefab.curves, &name), self.dt, &mut loc, &mut rot, prefab.root_bone_local_z_offset);
        c.m.elapsed = s.elapsed;
        c.m.playing = playing;
        let constrain = s.constrain_to_navmesh;
        let position = self.parts.agent.as_ref().map_or(self.pose.0, |a| a.position);
        let water = super::predator_ground::Water { layers: self.layers.as_ref(), heights: self.heights.as_ref(), position, flags: &mut self.entity_flags, changes: &mut self.flags };
        let mut env = super::predator_ground::GroundEnv { physics: None, dt: self.dt, water: Some(water) };
        let (Some(a), Some(nav)) = (&mut self.parts.agent, &self.nav) else {
            // TODO(exact): an owner without an agent or navmesh (vanilla's `Agent.Move` throws without one)
            self.pose = (loc, rot);
            return;
        };
        if constrain {
            let delta = math::sub(a.world_to_nav_space(loc, &env), a.world_to_nav_space(a.position, &env));
            // a lone unbatched move: vanilla's `transformBatchActive` is false outside path following
            let mut batch = rsf_ai::agent::batch::TransformBatch::default();
            let mut m = rsf_ai::agent::moves::Moving { agents: std::slice::from_mut(a), batch: &mut batch, navs: &[nav], alive: |_: usize| true };
            m.move_by(0, Some(0), delta, &mut env);
        } else {
            a.position = loc;
        }
        a.rotation = rsf_ai::agent::rotation::store_rotation(rot);
    }
}
