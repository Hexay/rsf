//! Tick ingestion: the client's delta-encoded `PlayerTick`.

use bevy_ecs::prelude::*;
use rsf_net::NetResult;
use rsf_proto::generated::global::PlayerTick;

use super::groups::SubscriberIndex;
use super::inventory::update_active_item;
use super::network::send_network_update_immediate;
use super::player::{Player, buttons, end_sleeping, life};
use super::PositionDirty;
use super::input_state_port::{InputMessage, InputState};
use super::player_flags;
use crate::math::Vec3;
use crate::net::ConnId;
use crate::sim::SimTime;

/// port: ServerMgr.OnPlayerTick → BasePlayer.OnReceivedTick — decode against the baseline and
/// refresh `lastTickTime`; a connection without a player is ignored (`packet.Player() == null`).
#[crate::probe::hit]
pub fn on_player_tick(world: &mut World, conn: ConnId, packet: &[u8]) -> NetResult<()> {
    let Some(&e) = world.resource::<SubscriberIndex>().0.get(&conn) else {
        return Ok(());
    };
    // `now` is the group update's clock; `lastTickTime` is `Time.time`.
    let (now, tick_time) = (world.resource::<SimTime>().seconds(), super::attack::attack_time(world));
    let Some(mut p) = world.get_mut::<Player>(e) else {
        return Ok(());
    };
    let tick = p.ticks.decode(packet)?;
    p.last_tick_time = Some(tick_time);
    on_receive_tick(world, e, &tick, now);
    Ok(())
}

/// port: PlayerBelt.CanHoldItem — not wounded or sleeping; mounted, only on a seat that
/// `CanHoldItems` (`canWieldItems`; MountedWeaponSeat never; AttackHeliGunnerSeat's gunner view
/// is not modelled: it holds).
#[crate::probe::hit]
fn belt_can_hold_item(world: &World, e: Entity) -> bool {
    if player_flags::get(world, e).is_none() {
        return false;
    }
    if crate::combat::wounded::is_wounded(world, e) || player_flags::is_sleeping(world, e) {
        return false;
    }
    if !player_flags::is_mounted(world, e) {
        return true;
    }
    let Some(seat) = player_flags::get_mounted(world, e) else {
        return true;
    };
    crate::deployable::ctx::prefab(world, seat).is_none_or(|s| {
        s.is("AttackHeliGunnerSeat")
            || !s.is("MountedWeaponSeat") && s.fields.vehicle.as_ref().is_none_or(|v| v.can_wield_items)
    })
}

/// `serverInput` from what `Player` keeps of it: both buttons, the current angles. TODO(exact):
/// no swallowed buttons, no previous angles.
fn input_state(p: &Player) -> InputState {
    let mut s = InputState::default();
    s.current = InputMessage { buttons: p.buttons.0, aim_angles: p.aim_angles, mouse_delta: p.mouse_delta };
    s.previous.buttons = p.buttons.1;
    s
}

/// port: BasePlayer.OnReceiveTick — input flips first; nothing moves while receiving the
/// snapshot or dead; a sleeper only wakes (just-pressed fire/jump/duck → EndSleeping + immediate
/// update) and holsters (`UpdateActiveItem(0)`). Awake: the tick's active item, model state,
/// then (not incapacitated) mount input, position and view angles.
#[crate::probe::hit]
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
        let mut s = input_state(&p);
        s.flip(&InputMessage {
            buttons: input.buttons,
            aim_angles: Vec3::from_proto(&input.aim_angles),
            mouse_delta: Vec3::from_proto(&input.mouse_delta),
        });
        p.buttons = (s.current.buttons, s.previous.buttons);
        p.mouse_delta = s.current.mouse_delta;
        p.aim_angles = s.current.aim_angles;
    }
    let (buttons, aim) = (p.buttons, [p.aim_angles.x, p.aim_angles.y, p.aim_angles.z]);
    // No stall tracking: `wasPlayerStalled` is false.
    if crate::plugins::player_hooks::player_tick(world, e, tick, false) {
        return;
    }
    if world.get::<Player>(e).is_none()
        || player_flags::is_receiving_snapshot(world, e)
        || super::flags_port::is_transfer_protected(world, e)
        || crate::plugins::player_hooks::player_input(world, e, buttons, aim)
    {
        return;
    }
    let Some(p) = world.get::<Player>(e) else {
        return;
    };
    if p.lifestate == life::DEAD {
        return;
    }
    if player_flags::is_sleeping(world, e) {
        let s = input_state(p);
        if s.was_just_pressed(buttons::FIRE_PRIMARY)
            || s.was_just_pressed(buttons::FIRE_SECONDARY)
            || s.was_just_pressed(buttons::JUMP)
            || s.was_just_pressed(buttons::DUCK)
        {
            end_sleeping(world, e);
            send_network_update_immediate(world, e);
        }
        update_active_item(world, e, 0);
        return;
    }
    // TODO IsRestrained → UpdateActiveItem(restraintItemId) (no restraints yet).
    let active = if belt_can_hold_item(world, e) { tick.active_item.0 } else { 0 };
    update_active_item(world, e, active);
    let Some(mut p) = world.get_mut::<Player>(e) else {
        return;
    };
    if let Some(ms) = &tick.model_state {
        p.model.tick = Some((**ms).clone());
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
    // port: ServerFinalizePlayers' `tickViewAngles != viewAngles` (Vector3 ==, approximate):
    // raw angles, and `transform.rotation` to identity [mobile mounts keep theirs: not modelled].
    let turned = tick
        .input_state
        .as_ref()
        .filter(|_| !invalid)
        .map(|i| Vec3::from_proto(&i.aim_angles))
        .filter(|a| !crate::math::unity::eq_v((*a).into(), p.view_angles.into()));
    if let Some(a) = turned {
        p.view_angles = a;
        p.transform_yaw = 0.0;
        super::body_facing::network_update(&mut p, a);
    }
    // Every tick enters the AntiHack tick path, unmoved ones too: its finalize this frame
    // (`antihack::antihack_frame`) is what zeroes `estimatedVelocity` once the player stands
    // still (UpdatePositionFromTick / UpdateRotationFromTick set `TickNeedsFinalizing`).
    super::antihack::receive_tick(world, e, tick);
    if invalid {
        if let Some(conn) = world.get::<Player>(e).and_then(|p| p.owner) {
            crate::conn::kick_player(world, conn, "Kicked: Invalid Rotation");
        }
        return;
    }
    if turned.is_some() {
        super::net_cache::invalidate(world, e);
        // port: BasePlayer.NetworkPositionTick — a turn alone is broadcast and schedules the group update.
        let mut ent = world.entity_mut(e);
        ent.remove::<super::player_pins::PreWindowView>();
        ent.insert(PositionDirty);
        super::network::try_schedule_group_update(&mut ent, now);
    }
}
