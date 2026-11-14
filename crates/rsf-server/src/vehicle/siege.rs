//! Siege weapons (`BaseSiegeWeapon`, `Catapult`, `BatteringRam`): pulling, the catapult's reload,
//! the ram's door and attack swing. The forces these put on the body (pull, recoil, the falling
//! door) are vanilla's rigidbody, which a replay's pinned poses carry (`super::track`).

use crate::base::flags::{RESERVED4, RESERVED12, UNUSED23};
use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;

use crate::base::flags::{self, BUSY, RESERVED14};
use crate::entity::bounds::world_frame;
use crate::entity::guards::{is_visible, max_distance};
use crate::entity::net_cached::with_query;
use crate::entity::player::{Player, flags as pflags, life};
use crate::entity::rpc::rpc_to_group;
use crate::entity::saved::Restored;
use crate::entity::{NetworkDirty, Transform};
use crate::sim::SimTime;
use crate::truth::StringPool;

/// `Catapult.progressTickRate`.
const RELOAD_TICK: f32 = 0.1;
/// The ram door's local position (`doorTransform.localPosition`, from a recording's effects).
const RAM_DOOR: [f32; 3] = [0.0, 1.23, -3.47];
/// The door's fall until a door wheel is grounded (`DoorBusyTick`), from a recording: physics.
const RAM_DOOR_FALL: f32 = 0.55;

/// `BaseSiegeWeapon.pullingPlayer` and `localPullPosition`.
#[derive(Component, Debug, Clone, Copy)]
pub struct Puller {
    player: Entity,
    local: PVec3,
}

/// `Catapult.reloadingPlayer` and the `ReloadProgress` invoke's next run.
#[derive(Component, Debug, Clone, Copy)]
pub struct Reloader {
    player: Entity,
    next: f32,
}

/// Pending timed work: the ram door landing open (`DoorBusyTick`), the swing's `Busy` reset.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct SiegeTimers {
    door_open_at: Option<f32>,
    unbusy_at: Option<f32>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Rpc {
    StartPulling,
    StopPulling,
    ReloadStart,
    CancelReload,
    OpenDoor,
    CloseDoor,
    WantsAttack,
}

fn rpc_of(world: &World, name: u32) -> Option<Rpc> {
    let pool = world.resource::<StringPool>();
    [
        ("SERVER_StartPulling", Rpc::StartPulling),
        ("SERVER_StopPulling", Rpc::StopPulling),
        ("SERVER_ReloadStart", Rpc::ReloadStart),
        ("SERVER_CancelReload", Rpc::CancelReload),
        ("RPC_OpenDoor", Rpc::OpenDoor),
        ("RPC_CloseDoor", Rpc::CloseDoor),
        ("SERVER_WantsAttack", Rpc::WantsAttack),
    ]
    .into_iter()
    .find(|(n, _)| pool.get(n) == name)
    .map(|(_, r)| r)
}

fn is(world: &World, e: Entity, t: &str) -> bool {
    super::prefab(world, e).is_some_and(|p| p.is(t))
}

/// The siege RPCs; `false` when `name` is none of them or the target is not that type.
pub fn on_rpc(world: &mut World, player: Entity, target: Entity, name: u32) -> bool {
    let Some(rpc) = rpc_of(world, name) else { return false };
    match rpc {
        Rpc::StartPulling | Rpc::StopPulling if !is(world, target, "BaseSiegeWeapon") => return false,
        Rpc::ReloadStart | Rpc::CancelReload if !is(world, target, "Catapult") => return false,
        Rpc::OpenDoor | Rpc::CloseDoor | Rpc::WantsAttack if !is(world, target, "BatteringRam") => return false,
        _ => {}
    }
    match rpc {
        Rpc::StartPulling if max_distance(world, target, player, 3.0) => start_pulling(world, player, target),
        Rpc::StopPulling => {
            if world.get::<Puller>(target).is_some_and(|p| p.player == player) {
                stop_pulling(world, target);
            }
        }
        Rpc::ReloadStart if max_distance(world, target, player, 3.0) && is_visible(world, target, player, 3.0) => {
            reload_start(world, player, target)
        }
        Rpc::CancelReload if max_distance(world, target, player, 3.0) && is_visible(world, target, player, 3.0) => {
            if world.get::<Reloader>(target).is_some_and(|r| r.player == player) {
                stop_reload(world, target);
            }
        }
        Rpc::OpenDoor if max_distance(world, target, player, 3.0) => {
            if crate::base::door::can_interact(world, player, true) && !door_busy(world, target) && !flags::has(world, target, UNUSED23) {
                open_door(world, target);
            }
        }
        Rpc::CloseDoor if max_distance(world, target, player, 3.0) => {
            if crate::base::door::can_interact(world, player, true) && !door_busy(world, target) && flags::has(world, target, UNUSED23) {
                close_door(world, target);
            }
        }
        Rpc::WantsAttack if max_distance(world, target, player, 3.0) => wants_attack(world, player, target),
        _ => tracing::debug!(target: "rsf_server::validate", "siege RPC: attribute guard"),
    }
    true
}

fn alive_awake(world: &World, p: Entity) -> bool {
    world.get::<Player>(p).is_some_and(|p| p.lifestate == life::ALIVE && !p.has(pflags::SLEEPING))
}

fn pos(world: &World, e: Entity) -> PVec3 {
    world.get::<Transform>(e).map_or(PVec3::ZERO, |t| t.position.into())
}

/// port: BaseSiegeWeapon.SERVER_StartPulling + CanPullNow + StartPulling — 3 calories, the pull
/// point in the weapon's frame, `Reserved12`. `IsStandingOnEntity` and player modifiers are not
/// modelled.
#[crate::probe::hit]
fn start_pulling(world: &mut World, player: Entity, target: Entity) {
    let mounted = world.get::<super::Mounted>(player).is_some();
    if flags::has(world, target, RESERVED12) || world.get::<Puller>(target).is_some() || mounted || !crate::base::door::can_interact(world, player, false) {
        tracing::debug!(target: "rsf_server::validate", "SERVER_StartPulling: CanPullNow");
        return;
    }
    if let Some(mut m) = world.get_mut::<crate::metabolism::Metabolism>(player) {
        m.calories.subtract(3.0);
    }
    crate::metabolism::send::send_changes(world, player);
    let (p, q) = world_frame(world, target);
    let local = q.rotate_inv(pos(world, player) - p);
    world.entity_mut(target).insert(Puller { player, local });
    flags::set(world, target, RESERVED12, true);
}

/// port: BaseSiegeWeapon.StopPulling
#[crate::probe::hit]
fn stop_pulling(world: &mut World, target: Entity) {
    world.entity_mut(target).remove::<Puller>();
    let id = world.resource::<StringPool>().get("CLIENT_StopPulling");
    rpc_to_group(world, target, id, Vec::new());
    flags::set(world, target, RESERVED12, false);
}

/// The catapult's `reloadProgress` (its save's `catapult.reloadProgress`).
fn reload_progress(world: &World, e: Entity) -> f32 {
    world.get::<Restored>(e).and_then(|r| r.0.catapult.as_ref()).map_or(0.0, |c| c.reload_progress)
}

fn set_reload_progress(world: &mut World, e: Entity, v: f32) {
    if let Some(mut r) = world.get_mut::<Restored>(e) {
        r.0.catapult.get_or_insert_with(Default::default).reload_progress = v;
    }
}

/// port: Catapult.SERVER_ReloadStart + CanReload (waterlogging not modelled).
#[crate::probe::hit]
fn reload_start(world: &mut World, player: Entity, target: Entity) {
    let can = !flags::has(world, target, RESERVED4) && !flags::has(world, target, RESERVED12) && reload_progress(world, target) != 1.0;
    if !crate::base::door::can_interact(world, player, false) || !can {
        return;
    }
    flags::set(world, target, RESERVED4, true);
    let now = world.resource::<SimTime>().seconds();
    world.entity_mut(target).insert(Reloader { player, next: now });
}

/// port: Catapult.StopPlayerReload
#[crate::probe::hit]
fn stop_reload(world: &mut World, target: Entity) {
    world.entity_mut(target).remove::<Reloader>();
    flags::set(world, target, RESERVED4, false);
}

/// port: Catapult.ReloadProgress — the reloader stays within 5 m (2D), alive and awake.
#[crate::probe::hit]
fn reload_tick(world: &mut World, target: Entity, r: Reloader) {
    let d = pos(world, r.player) - pos(world, target);
    if !alive_awake(world, r.player) || (d.x * d.x + d.z * d.z).sqrt() > 5.0 {
        stop_reload(world, target);
        return;
    }
    let time = super::prefab(world, target).and_then(|p| p.fields.vehicle.as_ref()).map_or(6.0, |v| v.reload_time);
    let mut v = reload_progress(world, target) + RELOAD_TICK / time;
    if v >= 1.0 {
        v = 1.0;
    }
    set_reload_progress(world, target, v);
    if v >= 1.0 {
        stop_reload(world, target);
    }
    world.entity_mut(target).insert(NetworkDirty);
}

fn door_busy(world: &World, e: Entity) -> bool {
    flags::has(world, e, RESERVED14)
}

fn door_effect(world: &mut World, ram: Entity, field: &str) {
    let fx = super::prefab(world, ram).and_then(|p| p.fields.vehicle.as_ref()).and_then(|v| v.effect(field).map(str::to_owned));
    if let Some(fx) = fx {
        let [x, y, z] = RAM_DOOR;
        crate::combat::effects::run_on(world, &fx, ram, 0, rsf_physics::v3(x, y, z), PVec3::ZERO, 0, 0);
    }
}

/// port: BatteringRam.OpenDoor — `Unused23` + `Reserved14`, the opening effect; the door falls
/// (physics) and `DoorBusyTick` lands it.
#[crate::probe::hit]
fn open_door(world: &mut World, ram: Entity) {
    flags::set(world, ram, UNUSED23, true);
    flags::set(world, ram, RESERVED14, true);
    door_effect(world, ram, "openEffect");
    let now = world.resource::<SimTime>().seconds();
    let mut t = world.get::<SiegeTimers>(ram).copied().unwrap_or_default();
    t.door_open_at = Some(now + RAM_DOOR_FALL);
    world.entity_mut(ram).insert(t);
}

/// port: BatteringRam.CloseDoor — the spring pulls it shut; `DoorBusyTick`'s closed check needs
/// the hinge angle (physics), so `Reserved14` stays until the door is back (not modelled).
#[crate::probe::hit]
fn close_door(world: &mut World, ram: Entity) {
    flags::set(world, ram, UNUSED23, false);
    flags::set(world, ram, RESERVED14, true);
    door_effect(world, ram, "closeEffect");
}

/// port: BatteringRam.SERVER_WantsAttack + CanAttack — `CLIENT_Attack`, the head's scan and impact
/// (`ram_attack`), `Busy` for `timeBetweenFire`. The driver's `InSafeZone` is not modelled.
#[crate::probe::hit]
fn wants_attack(world: &mut World, player: Entity, ram: Entity) {
    let driver = super::seats_of(world, ram)
        .into_iter()
        .filter(|&s| super::is_driver_seat(world, ram, s))
        .find_map(|s| super::mount::mounted_on(world, s));
    if driver != Some(player) || flags::has(world, ram, BUSY) {
        tracing::debug!(target: "rsf_server::validate", "SERVER_WantsAttack: not the driver or busy");
        return;
    }
    if !flags::has(world, ram, flags::ON) || flags::has(world, ram, flags::BROKEN) {
        tracing::debug!(target: "rsf_server::validate", "SERVER_WantsAttack: CanAttack (off or broken)");
        return;
    }
    let id = world.resource::<StringPool>().get("CLIENT_Attack");
    rpc_to_group(world, ram, id, Vec::new());
    super::ram_attack::start(world, ram, player);
    flags::set(world, ram, BUSY, true);
    let every = super::prefab(world, ram).and_then(|p| p.fields.vehicle.as_ref()).map_or(4.5, |v| v.time_between_fire);
    let now = world.resource::<SimTime>().seconds();
    let mut t = world.get::<SiegeTimers>(ram).copied().unwrap_or_default();
    t.unbusy_at = Some(now + every);
    world.entity_mut(ram).insert(t);
}

/// Per frame: `DoPullAction` (the puller strays a metre from its pull point, dies or sleeps:
/// `StopPulling`), the catapult's `ReloadProgress` invoke, the ram's timers.
pub fn frame(world: &mut World) {
    let now = world.resource::<SimTime>().seconds();
    let pulls: Vec<(Entity, Puller)> = with_query::<(Entity, &Puller), (), _>(world, |q, world| q.iter(world).map(|(e, p)| (e, *p)).collect());
    for (e, p) in pulls {
        let (o, q) = world_frame(world, e);
        let at = o + q.rotate(p.local);
        if !alive_awake(world, p.player) || (pos(world, p.player) - at).length() >= 1.0 {
            stop_pulling(world, e);
        }
    }
    let reloads: Vec<(Entity, Reloader)> = with_query::<(Entity, &Reloader), (), _>(world, |q, world| q.iter(world).map(|(e, r)| (e, *r)).collect());
    for (e, mut r) in reloads {
        while world.get::<Reloader>(e).is_some() && r.next <= now {
            r.next += RELOAD_TICK;
            world.entity_mut(e).insert(r);
            reload_tick(world, e, r);
        }
    }
    let timers: Vec<(Entity, SiegeTimers)> = with_query::<(Entity, &SiegeTimers), (), _>(world, |q, world| q.iter(world).map(|(e, t)| (e, *t)).collect());
    for (e, mut t) in timers {
        if t.door_open_at.is_some_and(|at| at <= now) {
            t.door_open_at = None;
            door_effect(world, e, "openBounceEffect");
            flags::set(world, e, RESERVED14, false);
        }
        if t.unbusy_at.is_some_and(|at| at <= now) {
            t.unbusy_at = None;
            flags::set(world, e, BUSY, false);
        }
        world.entity_mut(e).insert(t);
    }
}
