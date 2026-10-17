//! Tick ingestion: the client's delta-encoded `PlayerTick`.

use bevy_ecs::prelude::*;
use rsf_net::NetResult;

use super::groups::SubscriberIndex;
use super::network::{GROUP_UPDATE_DELAY, PendingGroupUpdate};
use super::player::Player;
use super::{PositionDirty, Transform};
use crate::math::Vec3;
use crate::net::ConnId;
use crate::sim::SimTime;

/// port: ServerMgr.OnPlayerTick → BasePlayer.OnReceivedTick → OnReceiveTick. M1 has no antihack:
/// the client's position and view angles are taken as they come. A connection without a player
/// is ignored (`packet.Player() == null`).
pub fn on_player_tick(world: &mut World, conn: ConnId, packet: &[u8]) -> NetResult<()> {
    let Some(&e) = world.resource::<SubscriberIndex>().0.get(&conn) else {
        return Ok(());
    };
    let now = world.resource::<SimTime>().seconds();
    let Some(mut p) = world.get_mut::<Player>(e) else {
        return Ok(());
    };
    let previous = p.ticks.baseline.position.clone();
    let tick = p.ticks.decode(packet)?;
    p.last_tick_time = Some(now);
    if let Some(ms) = &tick.model_state {
        p.model_state = (**ms).clone();
    }
    let angles = tick
        .input_state
        .as_ref()
        .map(|i| euler(Vec3::from_proto(&i.aim_angles)));
    if let Some(a) = angles {
        p.view_angles = a;
    }
    // Position is delta-encoded: only a tick that carries it moves the player.
    let moved_to = (tick.position != previous).then(|| Vec3::from_proto(&tick.position));
    let Some(mut tf) = world.get_mut::<Transform>(e) else {
        return Ok(());
    };
    let mut changed = false;
    if let Some(pos) = moved_to {
        tf.position = pos;
        changed = true;
    }
    if let Some(a) = angles
        && tf.rotation != a
    {
        tf.rotation = a;
        changed = true;
    }
    if changed {
        let mut ent = world.entity_mut(e);
        ent.insert(PositionDirty);
        if moved_to.is_some() && !ent.contains::<PendingGroupUpdate>() {
            ent.insert(PendingGroupUpdate {
                at: now + GROUP_UPDATE_DELAY,
            });
        }
    }
    Ok(())
}

/// `Quaternion.Euler(v).eulerAngles` keeps each angle in [0, 360) [inferred: pitch beyond ±90
/// would also re-pose, clients clamp it].
fn euler(v: Vec3) -> Vec3 {
    let wrap = |a: f32| a.rem_euclid(360.0);
    Vec3::new(wrap(v.x), wrap(v.y), wrap(v.z))
}
