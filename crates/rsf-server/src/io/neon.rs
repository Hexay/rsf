//! NeonSign's host side: the sign state (`deployable::signs::state`) mirrored into its node per
//! frame, and the graph's frame changes back into the sign (its `Save`) with `SetFrame` RPCs.

use bevy_ecs::prelude::*;
use rsf_io::kind::Kind;

use super::IoState;
use crate::deployable::ctx::{self, Args};
use crate::deployable::signs::state;

pub fn poll(world: &mut World) {
    let list: Vec<(u64, Entity)> = {
        let s = world.resource::<IoState>();
        s.io.nodes.values().filter(|n| matches!(n.kind, Kind::Neon(_))).filter_map(|n| Some((n.id, *s.ents.get(&n.id)?))).collect()
    };
    for (id, e) in list {
        let Some(s) = state::current(world, e) else { continue };
        let Some(n) = s.neon.as_ref() else { continue };
        let ids = s.texture_ids.as_deref().unwrap_or(&[]);
        let textured = (0..s.texture_count).map(|i| ids.get(i).is_some_and(|&t| t != 0)).collect();
        rsf_io::neon::sync_sign(&mut world.resource_mut::<IoState>().io, id, n.current_frame, n.animation_speed, textured);
    }
}

/// port: NeonSign.SwitchToFrame / UpdateFromInput's `currentFrame` + `ClientRPC(SetFrame)`.
#[crate::probe::hit]
pub fn set_frame(world: &mut World, e: Entity, frame: i32, send: bool) {
    state::edit(world, e, |_, s| {
        if let Some(n) = s.neon.as_mut() {
            n.current_frame = frame;
        }
    });
    if send {
        ctx::rpc_group(world, e, "SetFrame", Args::new().i32(frame));
    }
}

/// SetAnimationSpeed's loop restart while animating.
pub fn set_animation_speed(world: &mut World, e: Entity, speed: f32) {
    let Some(id) = super::node_id(world, e) else { return };
    if matches!(world.resource::<IoState>().io.nodes.get(&id).map(|n| &n.kind), Some(Kind::Neon(_))) {
        super::with_io(world, |io| rsf_io::neon::set_animation_speed(io, id, speed));
    }
}
