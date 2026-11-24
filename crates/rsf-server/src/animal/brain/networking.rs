//! `NPCNetworking.Tick`'s reads off an animal brain; `crate::npc::networking` does the rest.

use bevy_ecs::prelude::*;
use rsf_ai::networking::Inputs;
use rsf_ai::vision::sight::eye_transform;

use super::sight::{ServerSight, me};
use super::{Ai, Parts};

/// After the FSM tick, at the pose it left (`pose`: before the agent's own tick, which vanilla
/// runs after the whole FSM queue). `None` without an agent (vanilla's `Agent` would be null).
pub(super) fn inputs(world: &World, e: Entity, ai: &Ai, parts: &mut Parts, pose: ([f32; 3], [f32; 4]), now: f64) -> Option<Inputs> {
    let me = me(world, e, pose, now)?;
    let agent = parts.agent.as_ref()?;
    let (desired_swim_depth, override_direction) = (agent.ext.desired_swim_depth, agent.override_dir.is_some());
    let sw = ServerSight { me: Some(e), ..ServerSight::new(world, ai) };
    let lkp = parts.sight.find_target_lkp(&mut parts.senses, &sw, true, false, false, now);
    parts.senses.agent_cached |= lkp.is_some();
    let (_, eye_rotation) = eye_transform(me.center, me.position, me.rotation, lkp, override_direction, false);
    let has_target = parts.sight.find_target(&mut parts.senses, &sw, now).is_some();
    Some(Inputs { eye_rotation, desired_swim_depth, has_target })
}
