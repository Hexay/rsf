//! Tick ingestion: the client's delta-encoded `PlayerTick`.

use bevy_ecs::prelude::*;
use rsf_net::NetResult;
use rsf_proto::generated::global::PlayerTick;

use super::groups::SubscriberIndex;
use super::inventory::update_active_item;
use super::network::send_network_update_immediate;
use super::player::{Player, buttons, end_sleeping, flags, life};
use super::{PositionDirty, Transform};
use crate::math::Vec3;
use crate::net::ConnId;
use crate::sim::SimTime;

/// port: ServerMgr.OnPlayerTick → BasePlayer.OnReceivedTick — decode against the baseline and
/// refresh `lastTickTime`; a connection without a player is ignored (`packet.Player() == null`).
pub fn on_player_tick(world: &mut World, conn: ConnId, packet: &[u8]) -> NetResult<()> {
    let Some(&e) = world.resource::<SubscriberIndex>().0.get(&conn) else {
        return Ok(());
    };
    let now = world.resource::<SimTime>().seconds();
    let Some(mut p) = world.get_mut::<Player>(e) else {
        return Ok(());
    };
    let tick = p.ticks.decode(packet)?;
    p.last_tick_time = Some(now);
    on_receive_tick(world, e, &tick, now);
    Ok(())
}

/// port: BasePlayer.OnReceiveTick — input flips first; nothing moves while receiving the
/// snapshot or dead; a sleeper only wakes (just-pressed fire/jump/duck → EndSleeping + immediate
/// update) and holsters (`UpdateActiveItem(0)`). Awake: the tick's active item, model state,
/// then (not incapacitated) mount input, position and view angles.
fn on_receive_tick(
    world: &mut World,
    e: Entity,
    tick: &PlayerTick,
    now: f32,
) {
    let Some(mut p) = world.get_mut::<Player>(e) else {
        return;
    };
    if let Some(input) = &tick.input_state {
        p.buttons = (input.buttons, p.buttons.0);
        p.mouse_delta = Vec3::from_proto(&input.mouse_delta);
    }
    if p.has(flags::RECEIVING_SNAPSHOT) || p.lifestate == life::DEAD {
        return;
    }
    if p.has(flags::SLEEPING) {
        let (now_b, was) = p.buttons;
        let wake = buttons::FIRE_PRIMARY | buttons::FIRE_SECONDARY | buttons::JUMP | buttons::DUCK;
        if now_b & !was & wake != 0 {
            end_sleeping(world, e);
            send_network_update_immediate(world, e);
        }
        update_active_item(world, e, 0);
        return;
    }
    // No restraints or mounts yet: Belt.CanHoldItem holds.
    update_active_item(world, e, tick.active_item.0);
    let Some(mut p) = world.get_mut::<Player>(e) else {
        return;
    };
    if let Some(ms) = &tick.model_state {
        p.model_state = (**ms).clone();
    }
    // Incapacitated: the tick ends here — no mount input, position or rotation.
    if p.has(crate::combat::wounded::INCAPACITATED) {
        return;
    }
    crate::vehicle::player_server_input(world, e);
    let Some(mut p) = world.get_mut::<Player>(e) else {
        return;
    };
    // port: UpdateRotationFromTick's NaN kick (the decoder's ValidateFiniteValue already rejects them).
    let finite = |v: &rsf_proto::generated::unityengine::Vector3| v.x.is_finite() && v.y.is_finite() && v.z.is_finite();
    let invalid = tick.input_state.as_ref().is_some_and(|i| !finite(&i.aim_angles) || !finite(&i.mouse_delta));
    let angles = tick
        .input_state
        .as_ref()
        .filter(|_| !invalid)
        .map(|i| euler(Vec3::from_proto(&i.aim_angles)));
    if let Some(a) = angles.filter(|a| *a != p.view_angles) {
        p.view_angles = a;
        p.transform_yaw = 0.0;
    }
    // Every tick enters the AntiHack tick path, unmoved ones too: its finalize this frame
    // (`antihack::antihack_frame`) is what zeroes `estimatedVelocity` once the player stands
    // still (UpdatePositionFromTick / UpdateRotationFromTick set `TickNeedsFinalizing`).
    super::antihack::receive_tick(world, e, tick, now);
    if invalid {
        if let Some(conn) = world.get::<Player>(e).and_then(|p| p.owner) {
            crate::conn::kick(world, conn, "Kicked: Invalid Rotation");
        }
        return;
    }
    let Some(mut tf) = world.get_mut::<Transform>(e) else {
        return;
    };
    if let Some(a) = angles
        && tf.rotation != a
    {
        tf.rotation = a;
        world.entity_mut(e).insert(PositionDirty);
    }
}

/// `Quaternion.Euler(v).eulerAngles` keeps each angle in [0, 360) [inferred: pitch beyond ±90
/// would also re-pose, clients clamp it].
fn euler(v: Vec3) -> Vec3 {
    let wrap = |a: f32| a.rem_euclid(360.0);
    Vec3::new(wrap(v.x), wrap(v.y), wrap(v.z))
}
