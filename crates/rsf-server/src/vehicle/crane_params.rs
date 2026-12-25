//! `MagnetCrane.UpdateParams`: a crane's snapshot goes out every 0.1 s, driven or idle; and its
//! `Save` (`msg.crane`).

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{Crane, Entity as ProtoEntity};

use crate::entity::invoke::Invoke;
use crate::entity::{NetworkDirty, Networkable, invoke_lockstep};

pub const UPDATE_PARAMS: &str = "MagnetCrane.UpdateParams";
pub const PERIOD: f32 = 0.1;

fn is_crane(world: &World, e: Entity) -> bool {
    world
        .get::<Networkable>(e)
        .and_then(|n| world.resource::<crate::truth::Prefabs>().get(n.prefab_id))
        .is_some_and(|p| p.is("MagnetCrane"))
}

/// port: MagnetCrane.ServerInit — `InvokeRepeating(UpdateParams, 0, 0.1)`; a pinned crane's
/// (`populate::pin_live`) stands in for its ServerInit before the window.
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    if is_crane(world, e) {
        let delay = invoke_lockstep::saved_delay(world, e, UPDATE_PARAMS).unwrap_or(0.0);
        invoke_lockstep::invoke_repeating(world, e, Invoke::CraneUpdateParams, delay, PERIOD);
    }
}

/// `MagnetCrane.Save`'s `treadInput`: `(byte)((throttle + 1f) * 7f)` in each nibble, left low.
fn tread_input((left, right): (f32, f32)) -> i32 {
    let nibble = |t: f32| crate::math::cast::f64_u8((f64::from(t) + 1.0) * 7.0);
    i32::from(nibble(left).wrapping_add(nibble(right) << 4))
}

/// port: MagnetCrane.Save — the arms from the model (`vehicle::engine::crane`); a crane without
/// one (a replay's pinned body) keeps its restored record, else the field defaults (`yawState = 1`).
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, info: crate::entity::save::SaveInfo, msg: &mut ProtoEntity) {
    if !is_crane(world, e) {
        return;
    }
    let ((yaw, arm1, arm2), treads) = match (super::engine::crane::saved_state(world, e), msg.crane.as_deref()) {
        (Some(a), _) => a,
        (None, Some(_)) => return,
        (None, None) => ((1.0, 0.0, 0.0), (0.0, 0.0)),
    };
    msg.crane = Some(Box::new(Crane { yaw, arm1, arm2, time: crate::persist::clocks::fixed_time(world, info.game_time(world)), tread_input: tread_input(treads), ..Default::default() }));
}

/// port: MagnetCrane.UpdateParams — `SendNetworkUpdate`.
#[crate::probe::hit]
pub fn update_params(world: &mut World, e: Entity) {
    if world.get_entity(e).is_err() {
        return;
    }
    world.entity_mut(e).insert(NetworkDirty);
    invoke_lockstep::rearm(world, e, Invoke::CraneUpdateParams, PERIOD);
}
