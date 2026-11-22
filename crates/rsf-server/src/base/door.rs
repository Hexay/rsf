//! `Door`: open/close/knock/hatch RPCs (all `MaxDistance(3)`). The open state machine, the
//! animator's `Busy` window, closers and Save are `door_model`'s (over `rsf_deploy::doors`).

use bevy_ecs::prelude::*;

use super::flags::{self, OPEN, RESERVED1, RESERVED3};
use super::{lock, slots};
use crate::entity::bounds::position;
use crate::entity::flags_port::{is_busy, is_locked, is_open};
use crate::entity::player_flags;
use crate::entity::state_port::has_flag;
use crate::entity::network;
use crate::entity::player::{Player, life};
use crate::sim::SimTime;
use crate::truth::base_fields::DoorFields;

pub use super::door_model::{DoorState, fields};

pub const RPC_OPEN_DOOR: u32 = 3_314_360_565;
pub const RPC_CLOSE_DOOR: u32 = 3_999_508_679;
pub const RPC_KNOCK_DOOR: u32 = 1_487_779_344;
pub const RPC_TOGGLE_HATCH: u32 = 3_000_490_601;

/// port: BasePlayer.CanInteract(bool) — not transfer-protected; alive, awake, not spectating;
/// `usableWhileCrawling`: not incapacitated, else not wounded.
/// TODO(exact): `CurrentGestureIsSurrendering`, the restraint item's `BlockUse`, `HasActiveTelephone`.
#[crate::probe::hit]
pub fn can_interact(world: &World, player: Entity, while_crawling: bool) -> bool {
    let Some(p) = world.get::<Player>(player) else { return false };
    if crate::entity::flags_port::is_transfer_protected(world, player) {
        return false;
    }
    let blocked = player_flags::is_restrained(world, player) && restraint_blocks_use(world, player);
    !blocked
        && p.lifestate == life::ALIVE
        && !player_flags::is_sleeping(world, player)
        && !player_flags::is_spectating(world, player)
        && if while_crawling {
            !player_flags::is_incapacitated(world, player)
        } else {
            !crate::combat::wounded::is_wounded(world, player)
        }
}

/// `Belt.GetRestraintItem()?.BlockUse`. TODO(exact): no restraint items exist in ours (`GetRestraintItem` is null).
fn restraint_blocks_use(_world: &World, _player: Entity) -> bool {
    false
}

/// `canHandOpen` now (a restored record's `Load` may have cleared it).
fn can_hand_open(world: &World, door: Entity, d: &DoorFields) -> bool {
    world.get::<DoorState>(door).map_or(d.can_hand_open, |s| s.can_hand_open)
}

fn wounded(world: &World, player: Entity) -> bool {
    world
        .get::<Player>(player)
        .is_some_and(|p| p.has(crate::combat::wounded::WOUNDED))
}

/// Routes a door RPC; `false` when `target` is no door or the RPC is not one.
pub fn on_rpc(world: &mut World, player: Entity, target: Entity, name: u32) -> bool {
    let Some(d) = fields(world, target) else {
        return false;
    };
    if !matches!(
        name,
        RPC_OPEN_DOOR | RPC_CLOSE_DOOR | RPC_KNOCK_DOOR | RPC_TOGGLE_HATCH
    ) {
        return false;
    }
    if !crate::rpc_surface::guards::test(world, player, target, name, crate::rpc_surface::Guard::distance(3.0)) {
        tracing::debug!(target: "rsf_server::validate", "door RPC {name}: MaxDistance(3)");
        return true;
    }
    match name {
        RPC_OPEN_DOOR => open(world, player, target, &d),
        RPC_CLOSE_DOOR => close(world, player, target, &d),
        RPC_KNOCK_DOOR => knock(world, player, target, &d),
        _ => toggle_hatch(world, player, target, &d),
    }
    true
}

/// port: Door.RPC_OpenDoor — the wounded-open window (`Server_NotifyWoundedOpen`) is not
/// ported, so a crawler never opens; no delayed opening (GestureDoor), nav links; the push-box
/// invokes are engine triggers.
#[crate::probe::hit]
fn open(world: &mut World, player: Entity, door: Entity, d: &DoorFields) {
    if !can_interact(world, player, true)
        || !can_hand_open(world, door, d)
        || is_open(world, door)
        || is_busy(world, door)
        || is_locked(world, door)
        || wounded(world, player)
    {
        return;
    }
    if let Some(l) = slots::get_lock(world, door) {
        if !lock::on_try_to_open(world, l, player) {
            return;
        }
        touch_decay(world, door, l);
    }
    if d.can_reverse_open {
        let side = reverse_side(world, door, player);
        flags::set_local(world, door, RESERVED1, side);
    }
    flags::set_local(world, door, OPEN, true);
    network::send_network_update_immediate(world, door);
    crate::plugins::world_hooks::door_opened(world, door, player);
}

/// `Decay.BuildingDecayTouch` after a locked door opens (once a minute): resets the upkeep of
/// the door's building — decay timers live in `privilege::decay`, so this only stamps the time.
fn touch_decay(world: &mut World, door: Entity, l: Entity) {
    if !is_locked(world, l) {
        return;
    }
    let now = world.resource::<SimTime>().seconds();
    if let Some(mut s) = world.get_mut::<DoorState>(door)
        && s.decay_reset_last.is_none_or(|t| now - t > 60.0)
    {
        s.decay_reset_last = Some(now);
    }
}

/// `transform.InverseTransformPoint(player.position).x > 0`.
fn reverse_side(world: &World, door: Entity, player: Entity) -> bool {
    let (Some(dp), Some(pp)) = (position(world, door), position(world, player)) else {
        return false;
    };
    let q = crate::entity::bounds::rotation_of(world, door);
    q.conjugate().rotate(pp - dp).x > 0.0
}

/// port: Door.RPC_CloseDoor
#[crate::probe::hit]
fn close(world: &mut World, player: Entity, door: Entity, d: &DoorFields) {
    if !can_interact(world, player, true)
        || !can_hand_open(world, door, d)
        || !is_open(world, door)
        || is_busy(world, door)
        || is_locked(world, door)
        || wounded(world, player)
    {
        return;
    }
    if let Some(l) = slots::get_lock(world, door)
        && !lock::on_try_to_close(world, l, player)
    {
        return;
    }
    flags::set_local(world, door, OPEN, false);
    network::send_network_update_immediate(world, door);
    crate::plugins::interact_hooks::pair(world, rsf_plugins::Hook::OnDoorClosed, door, player);
}

/// port: Door.RPC_KnockDoor — 0.5 s apart; a knocker in `LowerCenterDecoration` knocks
/// (`DoorKnocker.Knock`), else the door's knock effect.
#[crate::probe::hit]
fn knock(world: &mut World, player: Entity, door: Entity, d: &DoorFields) {
    let now = world.resource::<SimTime>().seconds();
    let next = world.get::<DoorState>(door).map_or(f32::NEG_INFINITY, |s| s.next_knock);
    let Some(fx) = d.knock_effect.clone() else {
        return;
    };
    if !can_interact(world, player, true) || now < next {
        return;
    }
    if let Some(mut s) = world.get_mut::<DoorState>(door) {
        s.next_knock = now + 0.5;
    }
    if let Some(k) = slots::get_slot(world, door, slots::LOWER_CENTER_DECORATION)
        && crate::deployable::ctx::is(world, k, "DoorKnocker")
    {
        knocker_knock(world, k, player);
        return;
    }
    let zero = rsf_physics::Vec3::ZERO;
    crate::combat::effects::run_on(world, &fx, door, 0, zero, zero, 0, 0);
    crate::plugins::event_hooks::pair(world, rsf_plugins::Hook::OnDoorKnocked, door, player);
}

/// port: DoorKnocker.Knock — `ClientKnock(player.position)` to the knocker's network group.
#[crate::probe::hit]
fn knocker_knock(world: &mut World, knocker: Entity, player: Entity) {
    let p = position(world, player).unwrap_or(rsf_physics::Vec3::ZERO);
    let args = crate::deployable::ctx::Args::new().vec3([p.x, p.y, p.z]);
    crate::deployable::ctx::rpc_group(world, knocker, "ClientKnock", args);
    crate::plugins::event_hooks::pair(world, rsf_plugins::Hook::OnDoorKnocked, knocker, player);
}

/// port: Door.RPC_ToggleHatch — `Reserved3` flips (SendNetworkUpdate).
#[crate::probe::hit]
fn toggle_hatch(world: &mut World, player: Entity, door: Entity, d: &DoorFields) {
    if !can_interact(world, player, true) || !d.has_hatch {
        return;
    }
    if let Some(l) = slots::get_lock(world, door)
        && !lock::on_try_to_open(world, l, player)
    {
        return;
    }
    let on = has_flag(world, door, RESERVED3);
    flags::set(world, door, RESERVED3, !on);
}
