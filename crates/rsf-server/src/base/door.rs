//! `Door`: open/close/knock/hatch RPCs (all `MaxDistance(3)`), the server animator's `Busy`
//! window and the leaf colliders following the open state.

use bevy_ecs::prelude::*;

use super::flags::{self, BUSY, LOCKED, OPEN, RESERVED1, RESERVED3};
use super::{lock, slots};
use crate::entity::bounds::position;
use crate::entity::player::{Player, flags as pflags, life};
use crate::entity::{Networkable, colliders, network};
use crate::sim::SimTime;
use crate::truth::Prefabs;
use crate::truth::base_fields::DoorFields;

pub const RPC_OPEN_DOOR: u32 = 3_314_360_565;
pub const RPC_CLOSE_DOOR: u32 = 3_999_508_679;
pub const RPC_KNOCK_DOOR: u32 = 1_487_779_344;
pub const RPC_TOGGLE_HATCH: u32 = 3_000_490_601;

/// A door's server state: when the open/close animation ends (`OnAnimatorFinished`) and
/// `nextKnockTime`.
#[derive(Component, Debug, Clone, Copy, Default, PartialEq)]
pub struct DoorState {
    pub busy_until: Option<f32>,
    pub next_knock: f32,
    /// `decayResetTimeLast`.
    pub decay_reset_last: Option<f32>,
}

pub fn fields(world: &World, e: Entity) -> Option<DoorFields> {
    let n = world.get::<Networkable>(e)?;
    world.resource::<Prefabs>().get(n.prefab_id)?.fields.base.door.clone()
}

/// port: BasePlayer.CanInteract(usableWhileCrawling) — alive, awake, not spectating; wounded
/// only when crawling is allowed (and not incapacitated).
#[crate::probe::hit]
pub fn can_interact(world: &World, player: Entity, while_crawling: bool) -> bool {
    world.get::<Player>(player).is_some_and(|p| {
        let wounded = p.has(crate::combat::wounded::WOUNDED);
        let incap = p.has(crate::combat::wounded::INCAPACITATED);
        p.lifestate == life::ALIVE
            && !p.has(pflags::SLEEPING)
            && !p.has(pflags::SPECTATING)
            && (!wounded || (while_crawling && !incap))
    })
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
    if !crate::entity::guards::max_distance(world, target, player, 3.0) {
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
/// ported, so a crawler never opens; no delayed opening, nav links or blockage boxes.
#[crate::probe::hit]
fn open(world: &mut World, player: Entity, door: Entity, d: &DoorFields) {
    let busy = flags::has(world, door, BUSY) || flags::has(world, door, OPEN);
    if !can_interact(world, player, true)
        || !d.can_hand_open
        || busy
        || flags::has(world, door, LOCKED)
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
}

/// `Decay.BuildingDecayTouch` after a locked door opens (once a minute): resets the upkeep of
/// the door's building — decay timers live in `privilege::decay`, so this only stamps the time.
fn touch_decay(world: &mut World, door: Entity, l: Entity) {
    if !flags::has(world, l, LOCKED) {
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
        || !d.can_hand_open
        || !flags::has(world, door, OPEN)
        || flags::has(world, door, BUSY)
        || flags::has(world, door, LOCKED)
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
}

/// port: Door.RPC_KnockDoor — no door knockers: the knock effect on the door, 0.5 s apart.
#[crate::probe::hit]
fn knock(world: &mut World, player: Entity, door: Entity, d: &DoorFields) {
    let now = world.resource::<SimTime>().seconds();
    let next = world.get::<DoorState>(door).map_or(0.0, |s| s.next_knock);
    let Some(fx) = d.knock_effect.clone() else {
        return;
    };
    if !can_interact(world, player, true) || now < next {
        return;
    }
    if let Some(mut s) = world.get_mut::<DoorState>(door) {
        s.next_knock = now + 0.5;
    }
    let zero = rsf_physics::Vec3::ZERO;
    crate::combat::effects::run_on(world, &fx, door, 0, zero, zero, 0, 0);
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
    let on = flags::has(world, door, RESERVED3);
    flags::set(world, door, RESERVED3, !on);
}

/// port: Door.OnFlagsChanged + AnimatedBuildingBlock.UpdateAnimationParameters — an Open change
/// starts the animator (`Busy`, SendNetworkUpdate) until the clip's length
/// (`openAnimLength`/`closeAnimLength`, [inferred]: `OnAnimatorFinished` fires at the clip's
/// end); the leaf colliders exist only while closed and not busy.
#[crate::probe::hit]
pub fn on_flags_changed(world: &mut World, e: Entity, old: i32, new: i32) {
    let Some(d) = fields(world, e) else {
        return;
    };
    if (old ^ new) & OPEN != 0 && world.get::<DoorState>(e).is_some() {
        let len = if new & OPEN != 0 {
            d.open_anim_length
        } else {
            d.close_anim_length
        };
        let until = world.resource::<SimTime>().seconds() + len;
        if let Some(mut s) = world.get_mut::<DoorState>(e) {
            s.busy_until = Some(until);
        }
        flags::set(world, e, BUSY, true);
    }
    update_colliders(world, e);
}

/// The leaf's colliders: present iff neither `Open` nor `Busy`.
fn update_colliders(world: &mut World, e: Entity) {
    let closed = !flags::has(world, e, OPEN) && !flags::has(world, e, BUSY);
    let has = world.get::<colliders::EntityColliders>(e).is_some();
    if closed && !has {
        colliders::add_colliders(world, e);
    } else if !closed && has {
        colliders::remove_colliders(world, e);
    }
}

/// port: AnimatedBuildingBlock.OnAnimatorFinished → PutAnimatorToSleep — every frame: a
/// finished animation clears `Busy` (SendNetworkUpdate).
#[crate::probe::hit]
pub fn tick(world: &mut World) {
    let now = world.resource::<SimTime>().seconds();
    let mut due: Vec<(u64, Entity)> = crate::entity::net_cached::with_query::<(Entity, &Networkable, &DoorState), (), _>(world, |q, world| {
        q.iter(world).filter(|(_, _, s)| s.busy_until.is_some_and(|t| t <= now)).map(|(e, n, _)| (n.id.0, e)).collect()
    });
    due.sort_unstable();
    for (_, e) in due {
        if let Some(mut s) = world.get_mut::<DoorState>(e) {
            s.busy_until = None;
        }
        flags::set(world, e, BUSY, false);
    }
}
